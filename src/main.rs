use std::{path::Path, sync::Arc, time::Instant};

use tokio::sync::{mpsc, OwnedSemaphorePermit, Semaphore};

use config::Config;
use stats::{ReaderStats, ScannerStats, UploaderStats};

mod config;
mod helpers;
mod reader;
mod scanner;
mod stats;
mod uploader;

#[cfg(test)]
mod tests;

pub struct FileJob {
    pub path: Arc<Path>,
    pub size: u64,
}

pub struct Chunk {
    pub path: Arc<Path>,
    pub data: Vec<u8>,
    pub memory_permit: OwnedSemaphorePermit,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let config = Arc::new(Config::new());
    let scanner_stats = Arc::new(ScannerStats::default());
    let reader_stats = Arc::new(ReaderStats::default());
    let uploader_stats = Arc::new(UploaderStats::default());

    run_backup(config.clone(), scanner_stats.clone(), reader_stats.clone(), uploader_stats.clone()).await?;

    let total = start.elapsed();
    scanner_stats.print(total, config.scanner_threads);
    reader_stats.print(total);
    uploader_stats.print(total);
    println!("Total Time: {total:?}");

    Ok(())
}

async fn run_backup(
    config: Arc<Config>,
    scanner_stats: Arc<ScannerStats>,
    reader_stats: Arc<ReaderStats>,
    uploader_stats: Arc<UploaderStats>,
) -> Result<(), Box<dyn std::error::Error>> {
    let (files_tx, files_rx) = mpsc::channel(config.files_channel_limit);
    let (chunks_tx, chunks_rx) = mpsc::channel(config.reader_channel_limit);

    let uploader = Arc::new(uploader::Uploader::new(config.uploader_threads, config.bandwidth_limit_mbps)?);
    // Memory limit: 1 permit = 1 B
    let memory = Arc::new(Semaphore::new(config.max_memory_used_mb * 1024 * 1024));

    let (scanned, read, uploaded) = tokio::join!(
        scanner::scan_files(config.clone(), scanner_stats, files_tx),
        reader::read_files(files_rx, chunks_tx, config.clone(), memory, reader_stats),
        uploader::upload_files(chunks_rx, config, uploader, uploader_stats),
    );
    scanned?;
    read?;
    uploaded?;
    Ok(())
}
