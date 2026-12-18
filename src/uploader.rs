use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use crate::{Chunk, config::Config, helpers::acquire, stats::UploaderStats};

use reqwest::Client;
use thiserror::Error;

use tokio::{
    sync::{Mutex, Semaphore, mpsc::Receiver},
    task::{JoinError, JoinSet},
    time::Instant,
};

#[derive(Debug, Error)]
pub enum UploaderError {
    #[error("Client Error: {0}")]
    ClientError(#[from] reqwest::Error),
}

pub async fn upload_files(
    mut rx: Receiver<Chunk>,
    config: Arc<Config>,
    uploader_client: Arc<Uploader>,
    stats: Arc<UploaderStats>,
) -> Result<(), JoinError> {
    // Uploads off: for measuring the scanner and reader alone
    if !config.upload_enabled {
        skip_uploads(rx, &stats).await;
        return Ok(());
    }

    let upload_slots = Arc::new(Semaphore::new(config.uploader_threads));
    let mut upload_tasks: JoinSet<()> = JoinSet::new();
    let mut requests_sent = 0;
    // Without batching every chunk is sent alone
    let batch_size = if config.batch_uploads { config.bag_size_kb as usize * 1024 } else { 0 };

    while let Some(batch) = next_batch(&mut rx, batch_size).await {
        let (permit, waited) = acquire(&upload_slots, 1).await;
        stats.record_waiting_upload_slot(waited, batch.len());

        // Round robin
        let url = config.sas_url_pool[requests_sent % config.sas_url_pool.len()];
        requests_sent += 1;
        let uploader_client = Arc::clone(&uploader_client);
        let stats = Arc::clone(&stats);

        upload_tasks.spawn(async move {
            let _permit = permit;
            upload_batch(&uploader_client, url, batch, &stats).await;
        });
    }

    while let Some(result) = upload_tasks.join_next().await {
        result?;
    }
    stats.timer.finish();
    Ok(())
}

// Counts every chunk as uploaded as soon as it arrives, without sending it.
// The channel must still be emptied, or the readers would wait for room forever
async fn skip_uploads(mut rx: Receiver<Chunk>, stats: &UploaderStats) {
    while let Some(chunk) = rx.recv().await {
        stats.timer.start();
        record_uploaded(std::slice::from_ref(&chunk), vec![chunk.data.len()], stats);
    }
    stats.timer.finish();
}

// Takes chunks from the channel until they add up to `batch_size` bytes or more.
// The last batch can be smaller. Returns None when the channel is closed and empty.
async fn next_batch(rx: &mut Receiver<Chunk>, batch_size: usize) -> Option<Vec<Chunk>> {
    let mut batch = Vec::new();
    let mut batch_bytes = 0;
    while let Some(chunk) = rx.recv().await {
        batch_bytes += chunk.data.len();
        batch.push(chunk);
        if batch_bytes >= batch_size {
            return Some(batch);
        }
    }
    if batch.is_empty() { None } else { Some(batch) }
}

// Sends the chunks in one request. A failed upload is counted, not fatal.
// The chunks keep their memory permits until they are dropped at the end of this function.
async fn upload_batch(uploader_client: &Uploader, url: &str, mut batch: Vec<Chunk>, stats: &UploaderStats) {
    let sizes: Vec<usize> = batch.iter().map(|chunk| chunk.data.len()).collect();
    let data = join_chunks(&mut batch);

    let read_starts: Vec<std::time::Instant> = batch.iter().map(|chunk| chunk.read_start).collect();

    match uploader_client.upload_chunks(url, data, &read_starts, stats).await {
        Ok(()) => record_uploaded(&batch, sizes, stats),
        Err(e) => {
            for _ in &batch {
                stats.record_upload_failure();
            }
            println!("Upload File Error: {e}");
        }
    }
}

// Counts the chunks as uploaded, and a file once its last chunk is uploaded.
// `sizes` are the chunk sizes (the data may already be moved out of the chunks)
fn record_uploaded(batch: &[Chunk], sizes: Vec<usize>, stats: &UploaderStats) {
    for (chunk, size) in batch.iter().zip(sizes) {
        stats.record_upload(size);
        if chunk.file_chunks_left.fetch_sub(1, Ordering::Relaxed) == 1 {
            stats.record_file_uploaded();
        }
    }
}

// One request body. The data is moved out of the chunks, not copied
fn join_chunks(batch: &mut [Chunk]) -> Vec<u8> {
    if batch.len() == 1 {
        return std::mem::take(&mut batch[0].data);
    }
    let mut data = Vec::with_capacity(batch.iter().map(|chunk| chunk.data.len()).sum());
    for chunk in batch {
        data.append(&mut chunk.data);
    }
    data
}

pub struct Uploader {
    client: Client,
    limiter: Arc<BandwidthLimiter>,
}

impl Uploader {
    pub fn new(max_idle: usize, bandwidth_limit_mbps: u32) -> Result<Self, UploaderError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .tcp_keepalive(Duration::from_secs(60))
            .pool_max_idle_per_host(max_idle)
            .build()?;

        let limiter = BandwidthLimiter::new(bandwidth_limit_mbps);
        Ok(Self { client, limiter })
    }

    pub async fn upload_chunks(
        &self,
        sas_url: &str,
        data: Vec<u8>,
        // Read start time of each chunk in the request, for the read to sent time
        read_starts: &[std::time::Instant],
        stats: &UploaderStats,
    ) -> Result<(), UploaderError> {
        stats.timer.start();
        stats.record_limiter_wait(self.limiter.acquire(data.len()).await, read_starts.len());
        let body_size = data.len();
        let call_start = Instant::now();
        let response = self.client
            .put(sas_url)
            .header("x-ms-blob-type", "BlockBlob")
            .body(data)
            .send()
            .await;
        stats.record_network_call(body_size, call_start.elapsed(), read_starts.len());
        for read_start in read_starts {
            stats.record_read_to_sent(read_start.elapsed());
        }

        response?.error_for_status()?;
        Ok(())
    }
}

pub struct BandwidthLimiter {
    bytes_per_second: f64,
    next_available: Mutex<Instant>,
}

impl BandwidthLimiter {
    pub fn new(mbps: u32) -> Arc<Self> {
        Arc::new(Self {
            bytes_per_second: (mbps as f64 * 1_000_000.0) / 8.0,
            next_available: Mutex::new(Instant::now()),
        })
    }

    pub async fn acquire(&self, bytes: usize) -> Option<Duration> {
        let duration = Duration::from_secs_f64(
            bytes as f64 / self.bytes_per_second
        );
        let mut next = self.next_available.lock().await;
        let now: Instant = Instant::now();
        let scheduled = (*next).max(now);
        *next = scheduled + duration;
        drop(next);
        if scheduled <= now {
            return None;
        }
        tokio::time::sleep_until(scheduled).await;
        Some(now.elapsed())
    }
}
