use std::{sync::Arc, time::Instant};

// Experiments
#[path = "variants/scanner_fs_tokio.rs"]
mod scanner_fs_tokio;
#[path = "variants/scanner_simple.rs"]
mod scanner_simple;
#[path = "variants/reader_tokio.rs"]
mod reader_tokio;

mod config;
mod metrics;
mod scanner;
mod uploader;
mod reader;

#[cfg(test)]
mod tests;

// use scanner_simple as file_scanner;
// use scanner_fs_tokio as file_scanner;
use scanner as file_scanner;

use reader as file_reader;
// use reader_tokio as file_reader;


#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();

    let config = Arc::new(config::Config::new());
    
    // SCANNING FILES
    let files_list = match file_scanner::get_files_list(Arc::clone(&config)).await {
        Ok(files) => files,
        Err(e) => {
            eprintln!("Error Scanning Files list {}", e.to_string());
            std::process::exit(1);
        }
    };

    println!("Files Found: {:?}", files_list.len());


    // READING AND CHUNKING

    match file_reader::read_and_upload(files_list, config).await {
        Ok(files) => files,
        Err(e) => {
            eprintln!("Error Reading/Uploading Files list {}", e.to_string());
            std::process::exit(1);
        }
    };

    println!("Total Time taken: {:?}", start.elapsed());

    Ok(())
}
