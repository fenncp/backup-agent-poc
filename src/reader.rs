// This function would read files in chunk

// Input: List of files

// Read files in chunks and use uploader to upload to sas url

// Output: ()

use std::{
    fs::{DirEntry, File},
    io::{self, BufReader, Read},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use crate::{config::Config, uploader::{UploaderError, upload_chunks}};
use thiserror::Error;
use tokio::{sync::Semaphore, task::{JoinError, JoinSet}, time::sleep};

#[derive(Debug, Error)]
pub enum ReaderError {
    #[error("File operation failed: {0}")]
    FileError(#[from] io::Error),

    #[error("Tokio Error: {0}")]
    TokioError(#[from] JoinError),

    #[error("Uploader Error: {0}")]
    UploaderError(#[from] UploaderError),
}

pub async fn read_and_upload(
    files_list: Vec<DirEntry>,
    config: Arc<Config>,
) -> Result<(), ReaderError> {
    let mut tasks: JoinSet<Result<(), ReaderError>> = JoinSet::new();

    let semaphore = Arc::new(Semaphore::new(config.reader_threads));

    for entry in files_list {
        let metadata = entry.metadata()?;

        if metadata.is_dir() {
            // Ideally this won't happen
            continue;
        }

        let permit = semaphore
            .clone()
            .acquire_owned()
            .await
            .expect("Semaphore closed");

        let config_clone = config.clone();
        let path = entry.path();

        tasks.spawn(async move {
            let _permit = permit;
            read_file(path, &config_clone).await
        });
    }

    while let Some(result) = tasks.join_next().await {
        // Process completed task
        result??;
    }

    Ok(())
}

async fn read_file(path: PathBuf, config: &Config) -> Result<(), ReaderError> {
    // Store metadata simulation
    sleep(Duration::new(2, 0)).await;

    let read_chunk_size = (config.data_read_size_mb * 1024 * 1024) as usize;

    let file = File::open(path.clone())?;
    let mut reader = BufReader::new(file);

    let mut buffer = vec![0u8; read_chunk_size];

    let number_of_urls = config.number_of_sas_urls;
    let mut current_url_index = 0;

    loop {
        let bytes_read = reader.read(&mut buffer)?;

        if bytes_read == 0 {
            break;
        }

        println!("Read {} bytes from {:?}", bytes_read, path.file_name());

        let sas_urls: Vec<&'static str> = config
            .sas_url_pool
            .iter()
            .take(number_of_urls)
            .copied()
            .collect();

        println!("Uploading file to index: {}", current_url_index);
        upload_file(bytes_read, sas_urls.get(current_url_index).unwrap()).await?;

        current_url_index = (current_url_index + 1) % number_of_urls;
    }

    Ok(())
}

async fn upload_file(bytes_read: usize, url: &'static str) -> Result<(), ReaderError> {
    println!("Uploading bytes to {url}");

    upload_chunks(bytes_read, url).await?;

    Ok(())
}
