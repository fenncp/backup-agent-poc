use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use tokio::{
    sync::mpsc::{self, Sender},
    task::JoinSet,
};

use crate::{
    config::Config,
    helpers::blocking_send,
    stats::ScannerStats,
    FileJob,
};

pub async fn scan_files(config: Arc<Config>, files_tx: Sender<FileJob>, stats: Arc<ScannerStats>) {
    stats.timer.start();
    let (directories_tx, mut directories_rx) = mpsc::channel(config.scanner_channel_limit);
    let mut running_scans = JoinSet::new();
    let mut waiting_directories = vec![PathBuf::from(config.directory)];

    loop {
        while running_scans.len() < config.scanner_threads {
            let Some(directory) = waiting_directories.pop() else { break };
            let directories_tx = directories_tx.clone();
            let files_tx = files_tx.clone();
            let stats = stats.clone();
            running_scans.spawn_blocking(move || {
                scan_directory(&directory, &directories_tx, &files_tx, &stats);
            });
        }

        if running_scans.is_empty() && directories_rx.is_empty() {
            break;
        }

        let directories_waiting = !waiting_directories.is_empty();
        let start = Instant::now();
        let thread_freed = tokio::select! {
            Some(directory) = directories_rx.recv() => {
                waiting_directories.push(directory);
                false
            }
            _ = running_scans.join_next() => true,
        };
        if directories_waiting {
            stats.record_free_thread_wait(start.elapsed(), thread_freed);
        }
    }
    stats.timer.finish();
}

// Scan time is only the file system calls: reading the directory listing and each file's metadata
fn scan_directory(directory: &Path, directories_tx: &Sender<PathBuf>, files_tx: &Sender<FileJob>, stats: &ScannerStats) {
    let start = Instant::now();
    // collect() reads the whole listing here, so it is part of this time
    let entries = fs::read_dir(directory).map(|entries| entries.flatten().collect::<Vec<_>>());
    stats.record_scan_work(start.elapsed(), 1);
    let Ok(entries) = entries else {
        eprintln!("Failed to Read A Dir({:?})", directory.file_name());
        return;
    };

    for entry in entries {
        // Comes from the directory listing, no disk access
        let Ok(file_type) = entry.file_type() else { continue };

        if file_type.is_dir() {
            stats.record_directory_found();
            match blocking_send(directories_tx, entry.path()) {
                Ok(waited) => stats.record_directory_send_wait(waited),
                Err(_) => return,
            }
        } else if file_type.is_file() {
            let start = Instant::now();
            let metadata = entry.metadata();
            stats.record_scan_work(start.elapsed(), 1);
            let Ok(metadata) = metadata else { continue };
            let file = FileJob { path: entry.path().into() };

            match blocking_send(files_tx, file) {
                Ok(waited) => stats.record_file_sent(metadata.len(), waited),
                Err(_) => return,
            }
        }
    }
}
