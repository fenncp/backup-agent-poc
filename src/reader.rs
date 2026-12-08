
use std::{
    fs::{DirEntry, File},
    io::{self, Read},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    config::Config,
    stats::{ReaderStats, UploaderStats},
    uploader::{Uploader, UploaderError},
};

use thiserror::Error;

use tokio::{
    sync::{
        mpsc::{self, Sender, error::SendError},
        OwnedSemaphorePermit, Semaphore,
    },
    task::{JoinError, JoinSet},
};

// A chunk holds its memory permit until the upload finishes
type Chunk = (Vec<u8>, OwnedSemaphorePermit);

#[derive(Debug, Error)]
pub enum ReaderError {
    #[error("File operation failed: {0}")]
    FileError(#[from] io::Error),

    #[error("Tokio Error: {0}")]
    TokioError(#[from] JoinError),

    #[error("Uploader Error: {0}")]
    UploaderError(#[from] UploaderError),

    #[error("Sender Error: {0}")]
    SenderError(#[from] SendError<Chunk>),
}

pub async fn read_and_upload(
    files_list: Vec<DirEntry>,
    config: Arc<Config>,
    stats: Arc<ReaderStats>,
    uploader_stats: Arc<UploaderStats>,
) -> Result<(), ReaderError> {
    let mut reader_task: JoinSet<Result<(), ReaderError>> = JoinSet::new();
    let mut uploader_tasks: JoinSet<Result<(), UploaderError>> = JoinSet::new();

    let (tx, mut rx) = mpsc::channel::<Chunk>(config.reader_channel_limit);
    let tx_clone = tx.clone();

    let config_clone = config.clone();

    let uploader = Arc::new(Uploader::new(config.uploader_threads, config.bandwidth_limit_mbps)?);

    let read_semaphore = Arc::new(Semaphore::new(config.reader_threads));
    let upload_semaphore = Arc::new(Semaphore::new(config.uploader_threads));

    // Memory limit: 1 permit = 1 B
    let memory_semaphore = Arc::new(Semaphore::new(config.max_memory_used_mb * 1024 * 1024));

    let stats_clone = Arc::clone(&stats);

    reader_task.spawn(async move {
        let mut read_file_tasks: JoinSet<Result<(), ReaderError>> = JoinSet::new();

        for entry in files_list {
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(e) => {
                    stats_clone.record_file_failed();
                    println!("Read File Error: {}: {e}", entry.path().display());
                    continue;
                }
            };

            if metadata.is_dir() {
                continue;
            }

            let (permit, waited) = acquire(&read_semaphore, 1).await;
            stats_clone.record_waiting_reader_slot(waited);

            let path = entry.path();
            let memory_clone = Arc::clone(&memory_semaphore);
            let tx_clone = tx_clone.clone();
            let config_clone = config_clone.clone();
            let stats_clone = Arc::clone(&stats_clone);

            read_file_tasks.spawn(async move {
                let _permit = permit;
                // A file that can't be read (e.g. permission denied) is counted, not fatal
                if let Err(e) = read_file(path.clone(), &config_clone, tx_clone, memory_clone, Arc::clone(&stats_clone)).await {
                    stats_clone.record_file_failed();
                    println!("Read File Error: {}: {e}", path.display());
                }
                Ok(())
            });
        }

        while let Some(result) = read_file_tasks.join_next().await {
            result??;
        }

        Ok(())
    });

    drop(tx);

    loop {
        if rx.is_empty() && reader_task.is_empty() && uploader_tasks.is_empty() {
            break;
        }

        tokio::select! {
            Some((chunk, memory_permit)) = rx.recv() => {
                let sas_urls: Vec<&'static str> = config
                    .sas_url_pool
                    .iter()
                    .copied()
                    .collect();

                let current_url_index = rand::random_range(0..sas_urls.len());
                let url = sas_urls.get(current_url_index).unwrap().to_string();
                let uploader_clone = Arc::clone(&uploader);

                let (permit, waited) = acquire(&upload_semaphore, 1).await;
                uploader_stats.record_waiting_upload_slot(waited);

                let stats_clone = Arc::clone(&uploader_stats);
                uploader_tasks.spawn(async move {
                    let _permit = permit;
                    let _memory_permit = memory_permit;
                    upload_file(chunk, &url, uploader_clone, stats_clone).await
                });
            }

            Some(result) = reader_task.join_next() => {
                match result {
                    Ok(_) => (),
                    Err(e) => return Err(e.into()),
                };
            }

            Some(result) = uploader_tasks.join_next() => {
                match result {
                    Ok(_) => (),
                    Err(e) => return Err(e.into()),
                };
            }
        }
    }

    Ok(())
}

async fn read_file(
    path: PathBuf,
    config: &Config,
    tx: Sender<Chunk>,
    memory: Arc<Semaphore>,
    stats: Arc<ReaderStats>,
) -> Result<(), ReaderError> {
    let read_chunk_size = (config.data_read_size_mb * 1024 * 1024) as usize; // In bytes

    let mut file = tokio::task::spawn_blocking(move || File::open(path)).await??;

    loop {
        // Wait until there is memory for one more chunk (permit is released after upload)
        let (memory_permit, waited) = acquire(&memory, read_chunk_size as u32).await;
        stats.record_memory_wait(waited);
        let (returned_file, buffer, read_duration) = tokio::task::spawn_blocking(move || {
            let read_start = Instant::now();
            let mut buffer = vec![0u8; read_chunk_size];
            let mut filled = 0;
            while filled < buffer.len() {
                let n = file.read(&mut buffer[filled..])?;
                if n == 0 {
                    break;
                }
                filled += n;
            }
            buffer.truncate(filled);
            Ok::<_, io::Error>((file, buffer, read_start.elapsed()))
        })
        .await??;
        file = returned_file;
        let bytes_read = buffer.len();

        if bytes_read == 0 {
            break;
        }
        stats.record_read(bytes_read, read_duration);

        let waited = match tx.try_send((buffer, memory_permit)) {
            Ok(()) => None,
            Err(e) => {
                let send_start = Instant::now();
                tx.send(e.into_inner()).await?;
                Some(send_start.elapsed())
            }
        };
        stats.record_channel_send_wait(waited);
    }

    stats.record_file_completed();
    Ok(())
}

async fn upload_file(
    data: Vec<u8>,
    url: &str,
    uploader: Arc<Uploader>,
    stats: Arc<UploaderStats>,
) -> Result<(), UploaderError> {
    let bytes = data.len();
    uploader
        .upload_chunks(url, data, &stats)
        .await
        .inspect_err(|e| {
            stats.record_upload_failure();
            println!("Upload File Error: {e}");
        })?;
    stats.record_upload(bytes);

    Ok(())
}

// Takes `n` permits. Returns how long it waited (None if they were free right away).
async fn acquire(semaphore: &Arc<Semaphore>, n: u32) -> (OwnedSemaphorePermit, Option<Duration>) {
    if let Ok(permit) = semaphore.clone().try_acquire_many_owned(n) {
        return (permit, None);
    }
    let start = Instant::now();
    let permit = semaphore.clone().acquire_many_owned(n).await.expect("Semaphore closed");
    (permit, Some(start.elapsed()))
}
