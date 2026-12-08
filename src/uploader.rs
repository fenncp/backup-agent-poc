// Use reqwest for uploading files

use std::time::Duration;

use crate::stats::UploaderStats;

use reqwest::Client;
use thiserror::Error;

use tokio::{sync::Mutex, time::{Instant, sleep}};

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
                    // Handle 429 for retry
                    if !status.is_server_error() {
                        eprintln!("Client Error Occurred");
                        response.error_for_status()?;
                    }
                }
                Err(e) => {
                    eprintln!("Network Error {}", e);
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