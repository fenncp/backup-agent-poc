use std::{sync::atomic::Ordering, time::Duration};

use crate::{config::Config, helpers::acquire, stats::UploaderStats, Chunk};

use reqwest::Client;
use thiserror::Error;

use tokio::{
    sync::{mpsc::Receiver, Mutex, Semaphore},
    task::{JoinError, JoinSet},
    time::Instant,
};

use std::{
    sync::Arc,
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
    let upload_slots = Arc::new(Semaphore::new(config.uploader_threads));
    let mut upload_tasks: JoinSet<()> = JoinSet::new();
    let mut chunks_sent = 0;

    loop {
        let Some(Chunk { data, memory_permit, file_chunks_left }) = rx.recv().await else { break };

        let (permit, waited) = acquire(&upload_slots, 1).await;
        stats.record_waiting_upload_slot(waited);

        // Round robin
        let url = config.sas_url_pool[chunks_sent % config.sas_url_pool.len()];
        chunks_sent += 1;
        let uploader_client = Arc::clone(&uploader_client);
        let stats = Arc::clone(&stats);

        upload_tasks.spawn(async move {
            let _permit = permit;
            let _memory_permit = memory_permit; // Released after the upload
            let bytes = data.len();
            // A failed upload is counted, not fatal
            match uploader_client.upload_chunks(url, data, &stats).await {
                Ok(()) => {
                    stats.record_upload(bytes);
                    if file_chunks_left.fetch_sub(1, Ordering::Relaxed) == 1 {
                        stats.record_file_uploaded();
                    }
                }
                Err(e) => {
                    stats.record_upload_failure();
                    println!("Upload File Error: {e}");
                }
            }
        });
    }

    while let Some(result) = upload_tasks.join_next().await {
        result?;
    }
    stats.timer.finish();
    Ok(())
}

pub struct Uploader {
    client: Client,
    limiter: Arc<BandwidthLimiter>,
    upload_enabled: bool,
}

impl Uploader {
    pub fn new(max_idle: usize, bandwidth_limit_mbps: u32, upload_enabled: bool) -> Result<Self, UploaderError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .tcp_keepalive(Duration::from_secs(60))
            .pool_max_idle_per_host(max_idle)
            .build()?;

        let limiter = BandwidthLimiter::new(bandwidth_limit_mbps);
        Ok(Self { client, limiter, upload_enabled })
    }

    pub async fn upload_chunks(
        &self,
        sas_url: &str,
        data: Vec<u8>,
        stats: &UploaderStats,
    ) -> Result<(), UploaderError> {
        stats.timer.start();
        if !self.upload_enabled {
            return Ok(());
        }
        stats.record_limiter_wait(self.limiter.acquire(data.len()).await);
        let body_size = data.len();
        let call_start = Instant::now();
        let response = self.client
            .put(sas_url)
            .header("x-ms-blob-type", "BlockBlob")
            .body(data)
            .send()
            .await;
        stats.record_network_call(body_size, call_start.elapsed());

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
