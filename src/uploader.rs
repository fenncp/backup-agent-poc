// Use reqwest for uploading files

use std::time::Duration;

use thiserror::Error;
use tokio::time::sleep;


#[derive(Debug, Error)]
pub enum UploaderError {
    
}

pub async fn upload_chunks(bytes_read: usize, url: &'static str) -> Result<(), UploaderError> {

    // Upload chunk simulation
    sleep(Duration::new(2, 0)).await;

    Ok(())
}
