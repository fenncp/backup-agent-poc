use std::{sync::Arc, time::Instant};

// Experiments
#[path = "variants/scanner_fs_tokio.rs"]
mod scanner_fs_tokio;
#[path = "variants/scanner_simple.rs"]
mod scanner_simple;
#[path = "variants/reader_tokio.rs"]
mod reader_tokio;

mod config;
mod stats;
mod scanner;
mod uploader;
mod reader;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod test_support;

// use scanner_simple as file_scanner;
// use scanner_fs_tokio as file_scanner;
use scanner as file_scanner;

use reader as file_reader;
// use reader_tokio as file_reader;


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
    
    // SCANNING FILES
    let scanner_stats = Arc::new(stats::ScannerStats::default());
    let scan_start = Instant::now();
    let files_list = match file_scanner::get_files_list(Arc::clone(&config), Arc::clone(&scanner_stats)).await {
        Ok(files) => files,
        Err(e) => {
            eprintln!("Error Scanning Files list {}", e.to_string());
            std::process::exit(1);
        }
    };

    scanner_stats.print(scan_start.elapsed(), config.scanner_threads);

    // READING AND CHUNKING

    let reader_stats = Arc::new(stats::ReaderStats::default());
    let uploader_stats = Arc::new(stats::UploaderStats::default());
    let read_start = Instant::now();
    match file_reader::read_and_upload(files_list, config, Arc::clone(&reader_stats), Arc::clone(&uploader_stats)).await {
        Ok(files) => files,
        Err(e) => {
            eprintln!("Error Reading/Uploading Files list {}", e.to_string());
            std::process::exit(1);
        }
    };

    reader_stats.print(read_start.elapsed());
    uploader_stats.print(read_start.elapsed());

    println!("Total Time: {:?}", start.elapsed());

    Ok(())
}
