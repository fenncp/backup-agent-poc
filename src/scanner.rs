
use std::{
    collections::VecDeque, fs::{self, DirEntry}, io, path::PathBuf, sync::Arc,
};
use thiserror::Error;
use tokio::{
    sync::mpsc::{self, Sender},
    task::{JoinError, JoinSet},
};
use crate::config::Config;

#[derive(Debug, Error)]
pub enum ScannerError {
    #[error("File operation failed: {0}")]
    FileError(#[from] io::Error),

    #[error("Tokio Error: {0}")]
    TokioError(#[from] JoinError),
}

pub async fn get_files_list(
    config: Arc<Config>,
) -> Result<Vec<DirEntry>, ScannerError> {
    let mut files_list = Vec::new();
    let mut pending_dirs = VecDeque::new();
    let mut tasks: JoinSet<io::Result<Vec<DirEntry>>> = JoinSet::new();
    let (tx, mut rx) = mpsc::channel::<PathBuf>(config.bounded_channel_limit);

    // Spawn root directory
    let root = PathBuf::from(config.directory);
    let tx_root = tx.clone();

    tasks.spawn_blocking(move || {
        scan_directory(root, tx_root)
    });

    loop {
        // Schedule pending directories
        while tasks.len() < config.reader_threads {
            let Some(directory) = pending_dirs.pop_front() else {
                break;
            };
            let tx = tx.clone();
            tasks.spawn_blocking(move || {
                scan_directory(directory, tx)
            });
        }

        // Collect available directory messages
        while let Ok(directory) = rx.try_recv() {
            pending_dirs.push_back(directory);
        }

        if tasks.is_empty() && pending_dirs.is_empty() {
            break;
        }

        tokio::select! {
            // New directory discovered
            Some(directory) = rx.recv() => {
                pending_dirs.push_back(directory);
            }
            // Scanning task completed
            Some(result) = tasks.join_next(), if !tasks.is_empty() => {
                let discovered_files = result??;
                files_list.extend(discovered_files);
            }
        }
    }

    Ok(files_list)
}

// Synchronous function
fn scan_directory(
    directory: PathBuf,
    tx: Sender<PathBuf>,
) -> io::Result<Vec<DirEntry>> {
    println!("Scanning Directory: {}", directory.display());

    let mut local_files = Vec::new();

    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let file_type = entry.file_type()?;

        if file_type.is_dir() {
            // Blocking send from spawn_blocking thread
            tx.blocking_send(entry.path())
                .map_err(|_| io::Error::other("Channel closed"))?;
        } else if file_type.is_file() {
            local_files.push(entry);
        }
    }

    Ok(local_files)
}
