use std::time::Instant;

mod config;
mod metrics;
mod scanner_fs_tokio;
mod scanner_mpsc;
mod scanner;
mod uploader;

// use scanner as file_scanner;
// use scanner_fs_tokio as file_scanner;
use scanner_mpsc as file_scanner;


#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();

    let output_dir = "../../test-data";


    // GET LIST OF FILES TO BACKUP
    let files_list = match file_scanner::get_files_list(output_dir).await {
        Ok(files) => files,
        Err(e) => {
            eprintln!("Error Reading Files list {}", e.to_string());
            std::process::exit(1);
        }
    };

    println!("Files Found: {:?}", files_list.len());

    // CHUNKING

    // STORE METADATA AND BACKUP STATUS OF EACH FILE

    // UPLOAD FILES BY CHUNK TO SAS URL


    println!("Total Time taken: {:?}", start.elapsed());

    Ok(())
}
