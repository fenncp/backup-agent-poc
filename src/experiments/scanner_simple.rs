// reads files from given directory
use std::{fs::{self, DirEntry}, io, path::PathBuf, sync::Arc};
use crate::config::Config;

pub async fn get_files_list(output_dir: &str, config: Arc<Config>) -> io::Result<Vec<DirEntry>> {
    let mut dir_to_process = vec![PathBuf::from(output_dir)];
    let mut files_list = Vec::new();

    while dir_to_process.len() != 0 {
        let output_dir = dir_to_process.pop().expect("Won't Reach here");

        println!("Processing Directory: {:?}", output_dir.file_name());

        for entry in fs::read_dir(output_dir)? {
            let entry = entry?;
            let file_metadata = entry.metadata()?;
            if file_metadata.is_dir() {
                dir_to_process.push(entry.path());
            }
            if file_metadata.is_file() {
                files_list.push(entry);
            }
        }
    }

    Ok(files_list)
}
