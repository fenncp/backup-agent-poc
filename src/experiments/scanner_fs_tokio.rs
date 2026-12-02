
use std::{
    collections::VecDeque, io, path::PathBuf, sync::Arc,
};

use thiserror::Error;
use tokio::{
    fs::{self, DirEntry},
    sync::mpsc::{self, Sender},
    task::{JoinError, JoinSet},
};

use crate::config::Config;

#[derive(Debug, Error)]
pub enum ReaderError {
    #[error("File operation failed: {0}")]
    FileError(#[from] io::Error),

    #[error("Tokio Error: {0}")]
    TokioError(#[from] JoinError),
}

pub async fn get_files_list(
    output_dir: &str,
    config: Arc<Config>,
) -> Result<Vec<DirEntry>, ReaderError> {

    let mut files_list = Vec::new();
    let mut pending_dirs = VecDeque::new();

    let mut tasks: JoinSet<Result<Vec<DirEntry>, ReaderError>> =
        JoinSet::new();

    let (tx, mut rx) = mpsc::channel::<PathBuf>(1024);

    // Spawn root directory
    tasks.spawn(scan_directory(
        PathBuf::from(output_dir),
        tx.clone(),
    ));

    loop {
        // Schedule pending directories
        while tasks.len() < config.reader_threads {
            let Some(directory) = pending_dirs.pop_front() else {
                break;
            };

            tasks.spawn(scan_directory(directory, tx.clone()));
        }

        if tasks.is_empty() {
            break;
        }

        tokio::select! {
            // New directory discovered
            Some(directory) = rx.recv() => {
                pending_dirs.push_back(directory);
            }

            // Scanning task completed
            Some(result) = tasks.join_next() => {
                let discovered_files = result??;
                files_list.extend(discovered_files);
            }
        }
    }

    drop(tx);

    Ok(files_list)
}

async fn scan_directory(
    directory: PathBuf,
    tx: Sender<PathBuf>,
) -> Result<Vec<DirEntry>, ReaderError> {
    println!("Scanning Directory: {}", directory.display());

    let mut local_files = Vec::new();

    let mut entries = fs::read_dir(directory).await?;

    while let Some(entry) = entries.next_entry().await? {
        let file_type = entry.file_type().await?;

        if file_type.is_dir() {
            tx.send(entry.path())
                .await
                .map_err(|_| io::Error::other("Channel closed"))?;

        } else if file_type.is_file() {
            local_files.push(entry);
        }
    }

    Ok(local_files)
}
