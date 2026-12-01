use std::time::Instant;

mod config;
mod metrics;
mod reader;
mod uploader;


fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();

    let output_dir = "../../test-data";

    let files_list = match reader::get_files_list(output_dir) {
        Ok(files) => files,
        Err(e) => {
            eprintln!("Error Reading Files list {}", e.to_string());
            std::process::exit(1);
        }
    };

    println!("{:?}", files_list.len());
    println!("Total Time taken: {:?}", start.elapsed());

    Ok(())
}
