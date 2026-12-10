// Use reqwest for uploading files

use std::time::Duration;

use crate::{config::Config, helpers::{acquire, receive}, stats::UploaderStats, Chunk};

use reqwest::Client;
use thiserror::Error;

use tokio::{
    sync::{mpsc::Receiver, Mutex, Semaphore},
    task::{JoinError, JoinSet},
    time::{Instant, sleep},
};

use std::{
    sync::Arc,
};


#[derive(Debug, Error)]
pub enum UploaderError {
    #[error("Client Error: {}", describe(.0))]
    ClientError(#[source] reqwest::Error),

    #[error("Server Error")]
    ServerError,
}

// Drop the SAS URL (it contains the signature) before storing the error.
impl From<reqwest::Error> for UploaderError {
    fn from(e: reqwest::Error) -> Self {
        Self::ClientError(e.without_url())
    }
}

// Append the real cause (e.g. "connection reset by peer"), which reqwest's message hides.
fn describe(e: &reqwest::Error) -> String {
    let mut msg = e.to_string();
    let mut source = std::error::Error::source(e);
    while let Some(cause) = source {
        msg += &format!(" | caused by: {cause}");
        source = cause.source();
    }
    msg
}


// Uploads every chunk from `rx`, up to `uploader_threads` at a time. Returns when `rx` is closed and all uploads are done.
pub async fn upload_files(
    mut rx: Receiver<Chunk>,
    config: Arc<Config>,
    uploader: Arc<Uploader>,
    stats: Arc<UploaderStats>,
) -> Result<(), JoinError> {
    let upload_slots = Arc::new(Semaphore::new(config.uploader_threads));
    let mut upload_tasks: JoinSet<()> = JoinSet::new();

    loop {
        let (chunk, waited) = receive(&mut rx).await;
        stats.record_chunks_recv_wait(waited);
        let Some(Chunk { data, memory_permit, .. }) = chunk else { break };

        let (permit, waited) = acquire(&upload_slots, 1).await;
        stats.record_waiting_upload_slot(waited);

        let url = config.sas_url_pool[rand::random_range(0..config.sas_url_pool.len())];
        let uploader = Arc::clone(&uploader);
        let stats = Arc::clone(&stats);

        upload_tasks.spawn(async move {
            let _permit = permit;
            let _memory_permit = memory_permit; // Released after the upload
            let bytes = data.len();
            // A failed upload is counted, not fatal
            match uploader.upload_chunks(url, data, &stats).await {
                Ok(()) => stats.record_upload(bytes),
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
    Ok(())
}

pub struct Uploader {
    client: Client,
    limiter: Arc<BandwidthLimiter>,
}

impl Uploader {
    // Create the client once.
    pub fn new(max_idle: usize, bandwidth_limit_mbps: u32) -> Result<Self, UploaderError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .tcp_keepalive(Duration::from_secs(60))
            .pool_max_idle_per_host(max_idle)
            .build()?;

        let limiter = BandwidthLimiter::new(bandwidth_limit_mbps);

        Ok(Self { client, limiter })
    }

    // Reuse the same client for every upload.
    pub async fn upload_chunks(
        &self,
        sas_url: &str,
        data: Vec<u8>,
        stats: &UploaderStats,
    ) -> Result<(), UploaderError> {
        // Bytes clones share the buffer, so retries don't copy the chunk
        let data = bytes::Bytes::from(data);
        let retries = 3;
        let mut backoff = Duration::from_millis(1000); // in ms

        for attempt in 0..retries {
            stats.record_limiter_wait(self.limiter.acquire(data.len()).await);

            let call_start = Instant::now();
            let response = self.client
                .put(sas_url)
                .header("x-ms-blob-type", "BlockBlob")
                .body(data.clone())
                .send()
                .await;
            stats.record_network_call(call_start.elapsed());

            match response {
                Ok(response) => {
                    let status = response.status();
                    if status.is_success() {
                        return Ok(())
                    }
                    eprintln!("Error Status Code: {}", status.as_u16());
                    // Handle 429 for retry respecting Retry-After header
                    if !status.is_server_error() {
                        eprintln!("Client Error Occurred");
                        response.error_for_status()?;
                    }
                }
                Err(e) => {
                    // Drop the SAS URL (it contains the signature) before printing
                    eprintln!("Network Error: {}", describe(&e.without_url()));
                    // if !e.is_connect() && !e.is_timeout() {
                    //     return Err(e.into());
                    // }
                }
            }

            if attempt + 1 == retries {
                break;
            }
            let jitter = Duration::from_millis(rand::random_range(0..1000));
            sleep(backoff + jitter).await;
            backoff *= 2;
            println!("Retrying {} times", attempt+1)
        }

        Err(UploaderError::ServerError)
    }
}


pub struct BandwidthLimiter {
    bytes_per_second: f64,
    next_available: Mutex<Instant>,
}

impl BandwidthLimiter {
    pub fn new(mbps: u32) -> Arc<Self> {
        Arc::new(Self {
            // Convert Mbps to bytes per second.
            bytes_per_second: (mbps as f64 * 1_000_000.0) / 8.0,
            next_available: Mutex::new(Instant::now()),
        })
    }

    // Returns how long it waited (None if it could send right away)
    pub async fn acquire(&self, bytes: usize) -> Option<Duration> {
        // Calculate how long this payload should take.
        let duration = Duration::from_secs_f64(
            bytes as f64 / self.bytes_per_second
        );

        // Reserve bandwidth time.
        let mut next = self.next_available.lock().await;

        let now = Instant::now();
        let scheduled = (*next).max(now);

        *next = scheduled + duration;

        drop(next);

        // Wait until the reserved time.
        if scheduled <= now {
            return None;
        }
        tokio::time::sleep_until(scheduled).await;
        Some(now.elapsed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::support::start_server;
    use std::sync::atomic::Ordering;

    // 8 Mbps = 1,000,000 bytes per second
    #[tokio::test(start_paused = true)]
    async fn limiter_first_call_is_free_and_next_waits_for_its_slot() {
        let limiter = BandwidthLimiter::new(8);
        assert_eq!(limiter.acquire(100_000).await, None); // reserves 0.1s
        let waited = limiter.acquire(100_000).await.expect("should wait");
        assert!(waited >= Duration::from_millis(99) && waited <= Duration::from_millis(101), "{waited:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn limiter_queues_many_calls_one_after_another() {
        let limiter = BandwidthLimiter::new(8);
        let start = Instant::now();
        for _ in 0..5 {
            limiter.acquire(100_000).await;
        }
        // 5 calls of 0.1s: the 5th starts at 0.4s
        let took = start.elapsed();
        assert!(took >= Duration::from_millis(399) && took <= Duration::from_millis(401), "{took:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn limiter_zero_bytes_never_waits() {
        let limiter = BandwidthLimiter::new(8);
        assert_eq!(limiter.acquire(0).await, None);
        assert_eq!(limiter.acquire(0).await, None);
    }

    #[tokio::test(start_paused = true)]
    async fn limiter_is_free_again_after_idle_time() {
        let limiter = BandwidthLimiter::new(8);
        limiter.acquire(1_000_000).await; // slot of 1s
        sleep(Duration::from_secs(5)).await;
        assert_eq!(limiter.acquire(100_000).await, None);
    }

    #[tokio::test]
    async fn upload_succeeds_and_records_the_call() {
        let server = start_server(&[201]).await;
        let uploader = Uploader::new(2, 100_000).unwrap();
        let stats = UploaderStats::default();

        uploader.upload_chunks(server.url, vec![1u8; 5000], &stats).await.unwrap();

        assert_eq!(server.requests(), 1);
        assert_eq!(server.bytes(), 5000);
        assert!(stats.total_network_call_time_ns.load(Ordering::Relaxed) > 0);
    }

    #[tokio::test]
    async fn empty_chunk_uploads() {
        let server = start_server(&[201]).await;
        let uploader = Uploader::new(2, 100_000).unwrap();
        uploader.upload_chunks(server.url, vec![], &UploaderStats::default()).await.unwrap();
        assert_eq!((server.requests(), server.bytes()), (1, 0));
    }

    #[tokio::test]
    async fn server_error_is_retried_then_succeeds() {
        let server = start_server(&[500, 201]).await;
        let uploader = Uploader::new(2, 100_000).unwrap();
        uploader.upload_chunks(server.url, vec![1u8; 10], &UploaderStats::default()).await.unwrap();
        assert_eq!(server.requests(), 2);
    }

    #[tokio::test]
    async fn server_error_every_time_gives_up_after_3_tries() {
        let server = start_server(&[503]).await;
        let uploader = Uploader::new(2, 100_000).unwrap();
        let result = uploader.upload_chunks(server.url, vec![1u8; 10], &UploaderStats::default()).await;
        assert!(matches!(result, Err(UploaderError::ServerError)));
        assert_eq!(server.requests(), 3);
    }

    #[tokio::test]
    async fn client_error_is_not_retried_and_hides_the_url() {
        let server = start_server(&[403]).await;
        let uploader = Uploader::new(2, 100_000).unwrap();
        let err = uploader.upload_chunks(server.url, vec![1u8; 10], &UploaderStats::default()).await.unwrap_err();
        assert!(matches!(err, UploaderError::ClientError(_)));
        assert_eq!(server.requests(), 1);
        assert!(!err.to_string().contains("/blob"), "SAS url leaked: {err}");
    }

    #[tokio::test]
    async fn unreachable_server_gives_up_after_3_tries() {
        let uploader = Uploader::new(2, 100_000).unwrap();
        // Port 1 is closed: connection refused
        let result = uploader.upload_chunks("http://127.0.0.1:1/blob", vec![1u8; 10], &UploaderStats::default()).await;
        assert!(matches!(result, Err(UploaderError::ServerError)));
    }

    #[tokio::test]
    async fn bandwidth_wait_is_recorded_separately_from_the_call() {
        let server = start_server(&[201]).await;
        // 8 Mbps: a 200,000 byte chunk takes 0.2s of limiter time, so the 2nd upload waits
        let uploader = Uploader::new(2, 8).unwrap();
        let stats = UploaderStats::default();
        uploader.upload_chunks(server.url, vec![1u8; 200_000], &stats).await.unwrap();
        uploader.upload_chunks(server.url, vec![1u8; 200_000], &stats).await.unwrap();

        assert_eq!(stats.limiter_waits.load(Ordering::Relaxed), 1);
        let limiter_wait = stats.limiter_wait_ns.load(Ordering::Relaxed);
        assert!(limiter_wait > 100_000_000, "limiter wait too small: {limiter_wait}ns");
        // The HTTP calls to localhost are far faster than the limiter wait
        assert!(stats.total_network_call_time_ns.load(Ordering::Relaxed) < limiter_wait);
    }
}
