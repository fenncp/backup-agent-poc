// Use reqwest for uploading files

use std::time::{Duration, Instant};

use reqwest::Client;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum UploaderError {
    #[error("Client Error: {}", describe(.0))]
    ClientError(#[source] reqwest::Error),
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
}

impl Uploader {
    // Create the client once.
    pub fn new(max_idle: usize) -> Result<Self, UploaderError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .tcp_keepalive(Duration::from_secs(60))
            .pool_max_idle_per_host(max_idle)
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
        println!("Chunk uploaded in {:?}", start.elapsed());
        Ok(())
    }
}
