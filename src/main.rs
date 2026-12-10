use std::{
    path::Path,
    sync::{atomic::AtomicUsize, Arc},
    time::{Duration, Instant},
};

use tokio::sync::{
    mpsc::{self, Receiver, Sender},
    OwnedSemaphorePermit, Semaphore,
};

use config::Config;
use stats::Stats;

use crate::uploader::Uploader;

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
}

pub struct Chunk {
    pub data: Vec<u8>,
    pub memory_permit: OwnedSemaphorePermit,
    // Shared by all chunks of a file. The upload that brings it to 0 finishes the file
    pub file_chunks_left: Arc<AtomicUsize>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let config = Arc::new(Config::new());
    let stats = Stats::default();

    let progress = tokio::spawn(print_progress(stats.clone(), start));
    let result = run_backup(config.clone(), stats.clone()).await;
    progress.abort();
    result?;

    let total = start.elapsed();
    stats.print(total, config.scanner_threads);

    println!("Total Time: {total:?}");
    Ok(())
}

async fn print_progress(stats: Stats, start: Instant) {
    let mut redraw = false;
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        stats.print_progress(redraw, start.elapsed());
        redraw = true;
    }
}

fn create_channels(config: &Config) -> ((Sender<FileJob>, Receiver<FileJob>), (Sender<Chunk>, Receiver<Chunk>)) {
    (
        mpsc::channel(config.files_channel_limit),
        mpsc::channel(config.reader_channel_limit),
    )
}

async fn run_backup(
    config: Arc<Config>,
    stats: Stats,
) -> Result<(), Box<dyn std::error::Error>> {
    let ((files_tx, files_rx), (chunks_tx, chunks_rx)) = create_channels(&config);

    let uploader_client = Arc::new(Uploader::new(config.uploader_threads, config.bandwidth_limit_mbps)?);
    // Memory limit: 1 permit = 1 B
    let memory_limit = Arc::new(Semaphore::new(config.max_memory_used_mb * 1024 * 1024));

    let (_, read, uploaded) = tokio::join!(
        scanner::scan_files(config.clone(), files_tx, stats.scanner),
        reader::read_files(files_rx, chunks_tx, config.clone(), memory_limit, stats.reader),
        uploader::upload_files(chunks_rx, config, uploader_client, stats.uploader),
    );
    read?;
    uploaded?;
    Ok(())
}
