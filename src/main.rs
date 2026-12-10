use std::{path::Path, sync::Arc, time::Instant};

use tokio::sync::{
    mpsc::{self, Receiver, Sender},
    OwnedSemaphorePermit, Semaphore,
};

use reader::read_files;
use scanner::scan_files;
use uploader::{upload_files, Uploader};

mod config;
mod helpers;
mod stats;
mod scanner;
mod uploader;
mod reader;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod test_support;


#[cfg(feature = "dhat-heap")]
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Heap profile is written to dhat-heap.json when main returns
    #[cfg(feature = "dhat-heap")]
    let _profiler = dhat::Profiler::new_heap();

    let start = Instant::now();

    let config = Arc::new(config::Config::new());
    let scanner_stats = Arc::new(stats::ScannerStats::default());
    let reader_stats = Arc::new(stats::ReaderStats::default());
    let uploader_stats = Arc::new(stats::UploaderStats::default());

    if let Err(e) = run_pipeline(
        Arc::clone(&config),
        Arc::clone(&scanner_stats),
        Arc::clone(&reader_stats),
        Arc::clone(&uploader_stats),
    )
    .await
    {
        eprintln!("Pipeline Error: {e}");
        std::process::exit(1);
    }

    // The stages overlap, so each one is measured over the whole run
    scanner_stats.print(start.elapsed(), config.scanner_threads);
    reader_stats.print(start.elapsed());
    uploader_stats.print(start.elapsed());

    println!("Total Time: {:?}", start.elapsed());

    Ok(())
}

pub struct FileJob {
    pub path: Arc<Path>,
    pub size: u64,
}

pub struct Chunk {
    pub path: Arc<Path>,
    pub data: Vec<u8>,
    pub memory_permit: OwnedSemaphorePermit,
}

// No Process done for now
async fn process_chunks(mut rx: Receiver<Chunk>, tx: Sender<Chunk>) {
    while let Some(chunk) = rx.recv().await {
        // Do processing on chunk
        if tx.send(chunk).await.is_err() {
            break;
        }
    }
}

async fn run_pipeline(
    config: Arc<config::Config>,
    scanner_stats: Arc<stats::ScannerStats>,
    reader_stats: Arc<stats::ReaderStats>,
    uploader_stats: Arc<stats::UploaderStats>,
) -> Result<(), Box<dyn std::error::Error>> {
    let (files_tx, files_rx) = mpsc::channel(config.files_channel_limit);
    let (chunks_tx, chunks_rx) = mpsc::channel(config.reader_channel_limit);
    let (processed_tx, processed_rx) = mpsc::channel(config.processed_channel_limit);

    let uploader = Arc::new(Uploader::new(config.uploader_threads, config.bandwidth_limit_mbps)?);
    // Memory limit: 1 permit = 1 B
    let memory = Arc::new(Semaphore::new(config.max_memory_used_mb * 1024 * 1024));

    let (scanned, read, _, uploaded) = tokio::join!(
        scan_files(Arc::clone(&config), scanner_stats, files_tx),
        read_files(files_rx, chunks_tx, Arc::clone(&config), memory, reader_stats),
        process_chunks(chunks_rx, processed_tx),
        upload_files(processed_rx, config, uploader, uploader_stats),
    );
    scanned?;
    read?;
    uploaded?;
    Ok(())
}
