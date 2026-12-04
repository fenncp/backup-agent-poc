// This function would read files in chunk

// Input: List of files

// Read files in chunks and use uploader to upload to sas url

// Output: ()

use std::{
    fs::{DirEntry}, io::{self, Read}, path::PathBuf, sync::Arc, time::Duration,
};

use crate::{config::Config, uploader::{Uploader, UploaderError}};
use thiserror::Error;
use tokio::{fs::File, io::{AsyncReadExt, BufReader}, sync::{Semaphore, mpsc::{self, Sender, error::SendError}}, task::{JoinError, JoinSet}, time::sleep};

#[derive(Debug, Error)]
pub enum ReaderError {
    #[error("File operation failed: {0}")]
    FileError(#[from] io::Error),

    #[error("Tokio Error: {0}")]
    TokioError(#[from] JoinError),

    #[error("Uploader Error: {0}")]
    UploaderError(#[from] UploaderError),

    #[error("Sender Error: {0}")]
    SenderError(#[from] SendError<Vec<u8>>),
}

pub async fn read_and_upload(
    files_list: Vec<DirEntry>,
    config: Arc<Config>,
) -> Result<(), ReaderError> {
    let mut reader_tasks: JoinSet<Result<(), ReaderError>> = JoinSet::new();
    let mut uploader_tasks: JoinSet<Result<(), UploaderError>> = JoinSet::new();
    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(config.bounded_channel_limit);
    let tx_clone = tx.clone();

    let config_clone = config.clone();

    let uploader = Arc::new(Uploader::new(config.number_of_upload_clients)?);

    let read_semaphore = Arc::new(Semaphore::new(config.reader_threads));
    let upload_semaphore = Arc::new(Semaphore::new(config.number_of_upload_clients));

    reader_tasks.spawn(async move {
        let mut read_file_tasks: JoinSet<Result<(), ReaderError>> = JoinSet::new();
        for entry in files_list {
            let metadata = entry.metadata()?;

            if metadata.is_dir() {
                // Ideally this won't happen
                continue;
            }

            let permit = read_semaphore
                .clone()
                .acquire_owned()
                .await
                .expect("Semaphore closed");

            let path = entry.path();
            let tx_clone = tx_clone.clone();
            let config_clone = config_clone.clone();

            read_file_tasks.spawn(async move {
                let _permit = permit;
                read_file(path, &config_clone, tx_clone).await
            });


            while let Some(result) = read_file_tasks.join_next().await {
                // Process completed task
                result??;
            }

        }

        Ok(())
    });

    drop(tx);

    loop {
        if rx.is_empty() && reader_tasks.is_empty() && uploader_tasks.is_empty() {
            break;
        }

        tokio::select! {
            Some(chunk) = rx.recv() => {
                println!("Received Chunk Of Length: {}", chunk.len());

                let sas_urls: Vec<&'static str> = config
                    .sas_url_pool
                    .iter()
                    .copied()
                    .collect();

                let current_url_index = rand::random_range(0..sas_urls.len());
                let url = sas_urls.get(current_url_index).unwrap().to_string();
                let uploader_clone = Arc::clone(&uploader);

                let permit = upload_semaphore
                    .clone()
                    .acquire_owned()
                    .await
                    .expect("Semaphore closed");

                uploader_tasks.spawn(async move {
                    let _permit = permit;
                    upload_file(chunk, &url, uploader_clone).await
                });
            }

            Some(result) = reader_tasks.join_next() => {
                // Process completed task
                result??;
            }

            Some(result) = uploader_tasks.join_next() => {
                // Process completed task
                result??;
            }
        }
            
    }

    Ok(())
}

async fn read_file(path: PathBuf, config: &Config, tx: Sender<Vec<u8>>) -> Result<(), ReaderError> {
    // Store metadata simulation
    // sleep(Duration::new(2, 0)).await;

    let read_chunk_size = (config.data_read_size_mb * 1024 * 1024) as usize;
    let file = File::open(path.clone()).await?;
    let mut reader = BufReader::new(file);

    let mut buffer = vec![0u8; read_chunk_size];

    loop {
        let bytes_read = reader.read(&mut buffer).await?;

        if bytes_read == 0 {
            break;
        }

        println!("Read {} bytes from {:?}", bytes_read, path.file_name());

        tx.send(buffer[..bytes_read].to_vec()).await?;
    }

    Ok(())
}

async fn upload_file(data: Vec<u8>, url: &str, uploader: Arc<Uploader>) -> Result<(), UploaderError> {
    println!("Uploading bytes to {url}");

    uploader.upload_chunks(url, data).await?;

    Ok(())
}
