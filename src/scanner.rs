
use std::{
    collections::VecDeque, fs::{self, DirEntry}, io, path::PathBuf, sync::Arc, time::{Duration, Instant},
};
use thiserror::Error;
use tokio::{
    sync::mpsc::{self, Sender}, task::{JoinError, JoinSet},
};
use crate::{config::Config, stats::ScannerStats};

#[derive(Debug, Error)]
pub enum ScannerError {
    #[error("File operation failed: {0}")]
    FileError(#[from] io::Error),

    #[error("Tokio Error: {0}")]
    TokioError(#[from] JoinError),
}

pub async fn get_files_list(
    config: Arc<Config>,
    stats: Arc<ScannerStats>,
) -> Result<Vec<DirEntry>, ScannerError> {
    let mut files_list = Vec::new();
    let mut pending_dirs = VecDeque::new();
    let mut tasks: JoinSet<io::Result<Vec<DirEntry>>> = JoinSet::new();
    let (tx, mut rx) = mpsc::channel::<PathBuf>(config.scanner_channel_limit);

    // Spawn root directory
    let root = PathBuf::from(config.directory);
    let tx_root = tx.clone();

    let stats_clone = Arc::clone(&stats);
    tasks.spawn_blocking(move || {
        scan_directory(root, tx_root, stats_clone)
    });

    let (mut waiting_thread, mut waiting_idle) = (Duration::ZERO, Duration::ZERO);

    loop {
        // Collect available directory messages first, so they can be scheduled right away
        while let Ok(directory) = rx.try_recv() {
            pending_dirs.push_back(directory);
            stats.record_pending_dirs(pending_dirs.len());
        }

        // Schedule pending directories
        while tasks.len() < config.scanner_threads {
            let Some(directory) = pending_dirs.pop_back() else {
                break;
            };
            let tx = tx.clone();
            let stats_clone = Arc::clone(&stats);
            tasks.spawn_blocking(move || {
                scan_directory(directory, tx, stats_clone)
            });
        }

        if tasks.is_empty() && pending_dirs.is_empty() {
            break;
        }

        // Waiting = time in select! minus the work done when a result arrives.
        // Directories are queued but every thread is busy: waiting for a free thread.
        let dirs_waiting = !pending_dirs.is_empty();
        let step = Instant::now();
        let mut waited = Duration::ZERO;

        tokio::select! {
            // New directory discovered
            Some(directory) = rx.recv() => {
                waited = step.elapsed();

                pending_dirs.push_back(directory);
                stats.record_pending_dirs(pending_dirs.len());
            }

            // Scanning task completed
            Some(result) = tasks.join_next(), if !tasks.is_empty() => {
                waited = step.elapsed();

                let discovered_files = match result {
                    Ok(Ok(discovered_files)) => discovered_files,
                    Ok(Err(_)) => vec![], // Dir or File read issue
                    Err(e) => return Err(e.into()),
                };
                files_list.extend(discovered_files);
            }
        }

        if dirs_waiting {
            waiting_thread += waited;
        } else {
            waiting_idle += waited;
        }
    }
    stats.record_coordinator(waiting_thread, waiting_idle);

    Ok(files_list)
}

// Synchronous function, runs on a blocking thread
fn scan_directory(
    directory: PathBuf,
    tx: Sender<PathBuf>,
    stats: Arc<ScannerStats>,
) -> io::Result<Vec<DirEntry>> {
    let mut local_files = Vec::new();
    let mut total_files: u64 = 0;

    for entry in fs::read_dir(directory)
        .inspect_err(|e| eprintln!("Failed to Read Dir: {e}"))? {
        let entry = entry?;
        let file_type = entry.file_type()?;

        if file_type.is_dir() {
            let start = Instant::now();
            // Blocking send from a blocking thread
            tx.blocking_send(entry.path())
                .map_err(|_| io::Error::other("Channel closed"))?;
            stats.record_directory_send(start.elapsed());
        } else if file_type.is_file() {
            total_files += 1;
            local_files.push(entry);
        }
    }
    stats.record_directory_scan(total_files);

    Ok(local_files)
}
