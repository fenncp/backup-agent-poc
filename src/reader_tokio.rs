// reads files from given directory
use std::{io, path::PathBuf, sync::{Arc, Mutex}};
use std::{fs::{self, DirEntry}};
use thiserror::Error;
use tokio::{sync::Semaphore, task::{JoinError, JoinSet}};

#[derive(Debug, Error)]
pub enum ReaderError {
    #[error("File operation failed: {0}")]
    FileError(#[from] io::Error),

    #[error("Tokio Error: {0}")]
    TokioError(#[from] JoinError),

    #[error("Mutex poisoned: {0}")]
    MutexError(String),

    #[error("Failed to acquire exclusive ownership of files")]
    ArcOwnershipError,
}


pub async fn get_files_list(output_dir: &str) -> Result<Vec<DirEntry>, ReaderError> {
    let dir_to_process = Arc::new(
        Mutex::new(
            vec![PathBuf::from(output_dir)],
        )
    );
    let files_list = Arc::new(
        Mutex::new(
            Vec::new(),
        )
    );
    let mut tasks: JoinSet<Result<(), _>> = JoinSet::new();

    let threads_count = 16; // Seems ideal based on testing with different numbers

    let semaphore = Arc::new(Semaphore::new(threads_count));

    let dirs_clone = Arc::clone(&dir_to_process);
    let dirs_clone_two = Arc::clone(&dir_to_process);
    let files_clone = Arc::clone(&files_list);

    loop {
        let output_dir = {
            let mut output_dir_guard = match dirs_clone.lock() {
                Ok(output_dir_guard)  => output_dir_guard,
                Err(_) => {
                    eprintln!("Output Dir Guard Mutex Poisoned");
                    break;
                }
            };
            output_dir_guard.pop()
        };
        let dirs = Arc::clone(&dirs_clone_two);
        let files = Arc::clone(&files_clone);
 
        if let Some(output_dir) = output_dir {

            let semaphore = Arc::clone(&semaphore);
            let permit = match semaphore.clone().acquire_owned().await {
                Ok(permit) => permit,
                Err(err) => {
                    eprintln!("Failed to acquire semaphore permit: {}", err);
                    std::process::exit(1);
                }
            };

            println!("Processing Directory: {:?}", output_dir.file_name());

            tasks.spawn_blocking(move || -> io::Result<()> {
                let _permit = permit;
                for entry in fs::read_dir(output_dir)? {
                    let entry = entry?;
                    let file_metadata = entry.metadata()?;
                    if file_metadata.is_dir() {
                        let mut dirs_guard = match dirs.lock() {
                            Ok(guard) => guard,
                            Err(_) => {
                                eprintln!("Dirs Guard Mutex Poisoned");
                                break;
                            }
                        };
                        dirs_guard.push(entry.path());
                    }
                    if file_metadata.is_file() {
                        let mut files_guard = match files.lock() {
                            Ok(guard) => guard,
                            Err(_) => {
                                eprintln!("Files Guard Mutex Poisoned");
                                break;
                            }
                        };
                        files_guard.push(entry);
                    }
                }
                Ok(())
            });
        }

        if let Some(result) = tasks.join_next().await {
            match result {
                Ok(Ok(())) => {
                    println!("Task completed successfully");
                }
                Ok(Err(io_err)) => {
                    eprintln!("IO Error: {:?}", io_err.to_string());
                    return Err(ReaderError::FileError(io_err));
                }
                Err(join_err) => {
                    eprintln!("Tokio Error: {:?}", join_err.to_string());
                    return Err(ReaderError::TokioError(join_err));
                }
            }
        }

        if tasks.is_empty() && dir_to_process.lock().unwrap().is_empty() {
            println!("All Tasks Done");
            break;
        }

    }
    drop(files_clone);

    let files_list = Arc::try_unwrap(files_list)
        .map_err(|_| ReaderError::ArcOwnershipError)?
        .into_inner()
        .map_err(|e| ReaderError::MutexError(e.to_string()))?;

    Ok(files_list)
}
