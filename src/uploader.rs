// Use reqwest for uploading files

use std::time::{Duration, Instant};

use reqwest::Client;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum UploaderError {
    #[error("Client Error: {0}")]
    ClientError(#[from] reqwest::Error),
}


pub struct Uploader {
    client: Client,
}

impl Uploader {
    // Create the client once.
    pub fn new() -> Result<Self, UploaderError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .tcp_keepalive(Duration::from_secs(60))
            .pool_max_idle_per_host(32)
            .build()?;

        Ok(Self { client })
    }

    // Reuse the same client for every upload.
    pub async fn upload_chunks(
        &self,
        sas_url: &str,
        data: Vec<u8>,
    ) -> Result<(), UploaderError> {
        let start = Instant::now();
        self.client
            .put(sas_url)
            .header("x-ms-blob-type", "BlockBlob")
            .body(data)
            .send()
            .await?
            .error_for_status()?;
        println!("Chunk uploaded in {:?} seconds", start.elapsed());
        Ok(())
    }
}
