
use std::{
    fs::{DirEntry, File},
    io::{self, Read},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    config::Config,
    stats::{ReaderStats, UploaderStats},
    uploader::{Uploader, UploaderError},
};

use thiserror::Error;

use tokio::{
    sync::{
        mpsc::{self, Sender, error::SendError},
        OwnedSemaphorePermit, Semaphore,
    },
    task::{JoinError, JoinSet},
};

// A chunk holds its memory permit until the upload finishes
type Chunk = (Vec<u8>, OwnedSemaphorePermit);

#[derive(Debug, Error)]
pub enum ReaderError {
    #[error("File operation failed: {0}")]
    FileError(#[from] io::Error),

    #[error("Tokio Error: {0}")]
    TokioError(#[from] JoinError),

    #[error("Uploader Error: {0}")]
    UploaderError(#[from] UploaderError),

    #[error("Sender Error: {0}")]
    SenderError(#[from] SendError<Chunk>),
}

pub async fn read_and_upload(
    files_list: Vec<DirEntry>,
    config: Arc<Config>,
    stats: Arc<ReaderStats>,
    uploader_stats: Arc<UploaderStats>,
) -> Result<(), ReaderError> {
    let mut reader_task: JoinSet<Result<(), ReaderError>> = JoinSet::new();
    let mut uploader_tasks: JoinSet<Result<(), UploaderError>> = JoinSet::new();

    let (tx, mut rx) = mpsc::channel::<Chunk>(config.reader_channel_limit);
    let tx_clone = tx.clone();

    let config_clone = config.clone();

    let uploader = Arc::new(Uploader::new(config.uploader_threads, config.bandwidth_limit_mbps)?);

    let read_semaphore = Arc::new(Semaphore::new(config.reader_threads));
    let upload_semaphore = Arc::new(Semaphore::new(config.uploader_threads));

    // Memory limit: 1 permit = 1 B
    let memory_semaphore = Arc::new(Semaphore::new(config.max_memory_used_mb * 1024 * 1024));

    let stats_clone = Arc::clone(&stats);

    reader_task.spawn(async move {
        let mut read_file_tasks: JoinSet<Result<(), ReaderError>> = JoinSet::new();

        for entry in files_list {
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(e) => {
                    stats_clone.record_file_failed();
                    println!("Read File Error: {}: {e}", entry.path().display());
                    continue;
                }
            };

            if metadata.is_dir() {
                continue;
            }

            let (permit, waited) = acquire(&read_semaphore, 1).await;
            stats_clone.record_waiting_reader_slot(waited);

            let path = entry.path();
            let memory_clone = Arc::clone(&memory_semaphore);
            let tx_clone = tx_clone.clone();
            let config_clone = config_clone.clone();
            let stats_clone = Arc::clone(&stats_clone);

            read_file_tasks.spawn(async move {
                let _permit = permit;
                // A file that can't be read (e.g. permission denied) is counted, not fatal
                if let Err(e) = read_file(path.clone(), &config_clone, tx_clone, memory_clone, Arc::clone(&stats_clone)).await {
                    stats_clone.record_file_failed();
                    println!("Read File Error: {}: {e}", path.display());
                }
                Ok(())
            });
        }

        while let Some(result) = read_file_tasks.join_next().await {
            result??;
        }

        Ok(())
    });

    drop(tx);

    loop {
        if rx.is_empty() && reader_task.is_empty() && uploader_tasks.is_empty() {
            break;
        }

        tokio::select! {
            Some((chunk, memory_permit)) = rx.recv() => {
                let sas_urls: Vec<&'static str> = config
                    .sas_url_pool
                    .iter()
                    .copied()
                    .collect();

                let current_url_index = rand::random_range(0..sas_urls.len());
                let url = sas_urls.get(current_url_index).unwrap().to_string();
                let uploader_clone = Arc::clone(&uploader);

                let (permit, waited) = acquire(&upload_semaphore, 1).await;
                uploader_stats.record_waiting_upload_slot(waited);

                let stats_clone = Arc::clone(&uploader_stats);
                uploader_tasks.spawn(async move {
                    let _permit = permit;
                    let _memory_permit = memory_permit;
                    upload_file(chunk, &url, uploader_clone, stats_clone).await
                });
            }

            Some(result) = reader_task.join_next() => {
                match result {
                    Ok(_) => (),
                    Err(e) => return Err(e.into()),
                };
            }

            Some(result) = uploader_tasks.join_next() => {
                match result {
                    Ok(_) => (),
                    Err(e) => return Err(e.into()),
                };
            }
        }
    }

    Ok(())
}

async fn read_file(
    path: PathBuf,
    config: &Config,
    tx: Sender<Chunk>,
    memory: Arc<Semaphore>,
    stats: Arc<ReaderStats>,
) -> Result<(), ReaderError> {
    let read_chunk_size = (config.data_read_size_mb * 1024 * 1024) as usize; // In bytes

    let (mut file, file_size) = tokio::task::spawn_blocking(move || {
        let file = File::open(path)?;
        let size = file.metadata()?.len() as usize;
        Ok::<_, io::Error>((file, size))
    })
    .await??;

    // Read only the file's size, so small files don't reserve a whole chunk or do an extra empty read
    let mut remaining = file_size;
    while remaining > 0 {
        let size = remaining.min(read_chunk_size);

        // Wait until there is memory for this chunk (permit is released after upload)
        let (memory_permit, waited) = acquire(&memory, size as u32).await;
        stats.record_memory_wait(waited);
        let (returned_file, buffer, read_duration) = tokio::task::spawn_blocking(move || {
            let read_start = Instant::now();
            let mut buffer = vec![0u8; size];
            let mut filled = 0;
            while filled < buffer.len() {
                let n = file.read(&mut buffer[filled..])?;
                if n == 0 {
                    break;
                }
                filled += n;
            }
            buffer.truncate(filled);
            Ok::<_, io::Error>((file, buffer, read_start.elapsed()))
        })
        .await??;
        file = returned_file;
        let bytes_read = buffer.len();

        // File got shorter since it was opened
        if bytes_read == 0 {
            break;
        }
        remaining -= bytes_read;
        stats.record_read(bytes_read, read_duration);

        let waited = match tx.try_send((buffer, memory_permit)) {
            Ok(()) => None,
            Err(e) => {
                let send_start = Instant::now();
                tx.send(e.into_inner()).await?;
                Some(send_start.elapsed())
            }
        };
        stats.record_channel_send_wait(waited);
    }

    stats.record_file_completed();
    Ok(())
}

async fn upload_file(
    data: Vec<u8>,
    url: &str,
    uploader: Arc<Uploader>,
    stats: Arc<UploaderStats>,
) -> Result<(), UploaderError> {
    let bytes = data.len();
    uploader
        .upload_chunks(url, data, &stats)
        .await
        .inspect_err(|e| {
            stats.record_upload_failure();
            println!("Upload File Error: {e}");
        })?;
    stats.record_upload(bytes);

    Ok(())
}

// Takes `n` permits. Returns how long it waited (None if they were free right away).
async fn acquire(semaphore: &Arc<Semaphore>, n: u32) -> (OwnedSemaphorePermit, Option<Duration>) {
    if let Ok(permit) = semaphore.clone().try_acquire_many_owned(n) {
        return (permit, None);
    }
    let start = Instant::now();
    let permit = semaphore.clone().acquire_many_owned(n).await.expect("Semaphore closed");
    (permit, Some(start.elapsed()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TempDir, start_server, test_config};
    use std::sync::atomic::Ordering;

    const MIB: usize = 1024 * 1024;

    struct Run {
        result: Result<(), ReaderError>,
        reader: Arc<ReaderStats>,
        uploader: Arc<UploaderStats>,
    }

    async fn run(files: Vec<DirEntry>, config: Config) -> Run {
        let reader = Arc::new(ReaderStats::default());
        let uploader = Arc::new(UploaderStats::default());
        // A timeout turns a deadlock into a failure
        let result = tokio::time::timeout(
            Duration::from_secs(60),
            read_and_upload(files, Arc::new(config), reader.clone(), uploader.clone()),
        )
        .await
        .expect("read_and_upload hung");
        Run { result, reader, uploader }
    }

    #[tokio::test]
    async fn acquire_is_immediate_when_free() {
        let semaphore = Arc::new(Semaphore::new(5));
        let (_permit, waited) = acquire(&semaphore, 3).await;
        assert!(waited.is_none());
        assert_eq!(semaphore.available_permits(), 2);
    }

    #[tokio::test]
    async fn acquire_waits_until_permits_are_released() {
        let semaphore = Arc::new(Semaphore::new(2));
        let (held, _) = acquire(&semaphore, 2).await;

        let releaser = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            drop(held);
        });
        let (_permit, waited) = acquire(&semaphore, 1).await;
        assert!(waited.expect("should have waited") >= Duration::from_millis(40));
        releaser.await.unwrap();
    }

    #[tokio::test]
    async fn empty_file_list_does_nothing() {
        let server = start_server(&[201]).await;
        let dir = TempDir::new();
        let r = run(vec![], test_config(dir.path(), server.url)).await;
        r.result.unwrap();
        assert_eq!(server.requests(), 0);
        assert_eq!(r.reader.completed_files.load(Ordering::Relaxed), 0);
    }

    // Chunk edge cases: empty, 1 byte, exactly one chunk, one chunk + 1 byte, 2.5 chunks
    #[tokio::test]
    async fn splits_files_into_chunks_and_uploads_every_byte() {
        let server = start_server(&[201]).await;
        let dir = TempDir::new();
        let sizes = [0, 1, MIB, MIB + 1, 5 * MIB / 2];
        for (i, size) in sizes.iter().enumerate() {
            dir.file(&format!("f{i}"), *size);
        }

        let r = run(dir.entries(), test_config(dir.path(), server.url)).await;
        r.result.unwrap();

        let total: usize = sizes.iter().sum();
        assert_eq!(server.requests(), 1 + 1 + 2 + 3); // empty file sends nothing
        assert_eq!(server.bytes(), total as u64);

        assert_eq!(r.reader.completed_files.load(Ordering::Relaxed), 5);
        assert_eq!(r.reader.failed_files.load(Ordering::Relaxed), 0);
        assert_eq!(r.reader.total_bytes_read.load(Ordering::Relaxed), total as u64);
        assert_eq!(r.reader.total_chunks_read.load(Ordering::Relaxed), 7);
        assert_eq!(r.uploader.total_upload_chunks.load(Ordering::Relaxed), 7);
        assert_eq!(r.uploader.total_bytes_uploaded.load(Ordering::Relaxed), total as u64);
        assert_eq!(r.uploader.failed_uploads.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn folders_in_the_list_are_skipped() {
        let server = start_server(&[201]).await;
        let dir = TempDir::new();
        dir.file("a", 10);
        dir.dir("sub");

        let r = run(dir.entries(), test_config(dir.path(), server.url)).await;
        r.result.unwrap();
        assert_eq!(r.reader.completed_files.load(Ordering::Relaxed), 1);
        assert_eq!(r.reader.failed_files.load(Ordering::Relaxed), 0);
        assert_eq!(server.requests(), 1);
    }

    #[tokio::test]
    async fn file_deleted_after_scan_is_counted_as_failed_and_others_continue() {
        let server = start_server(&[201]).await;
        let dir = TempDir::new();
        let gone = dir.file("gone", 10);
        dir.file("stays", 10);
        let entries = dir.entries();
        std::fs::remove_file(gone).unwrap();

        let r = run(entries, test_config(dir.path(), server.url)).await;
        r.result.unwrap();
        assert_eq!(r.reader.failed_files.load(Ordering::Relaxed), 1);
        assert_eq!(r.reader.completed_files.load(Ordering::Relaxed), 1);
        assert_eq!(server.requests(), 1);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unreadable_file_is_counted_as_failed_and_others_continue() {
        use std::os::unix::fs::PermissionsExt;
        let server = start_server(&[201]).await;
        let dir = TempDir::new();
        let locked = dir.file("locked", 10);
        dir.file("ok", 10);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let can_still_read = std::fs::File::open(&locked).is_ok(); // true when running as root

        let r = run(dir.entries(), test_config(dir.path(), server.url)).await;
        r.result.unwrap();

        let failed = if can_still_read { 0 } else { 1 };
        assert_eq!(r.reader.failed_files.load(Ordering::Relaxed), failed);
        assert_eq!(r.reader.completed_files.load(Ordering::Relaxed), 2 - failed);
    }

    // The memory limit is exactly one chunk: chunks must go through one at a time without deadlock
    #[tokio::test]
    async fn memory_limit_of_one_chunk_still_finishes() {
        let server = start_server(&[201]).await;
        let dir = TempDir::new();
        for i in 0..6 {
            dir.file(&format!("f{i}"), 2 * MIB);
        }
        let mut config = test_config(dir.path(), server.url);
        config.max_memory_used_mb = 1;

        let r = run(dir.entries(), config).await;
        r.result.unwrap();
        assert_eq!(server.requests(), 12);
        assert!(r.reader.memory_waits.load(Ordering::Relaxed) > 0, "should have waited for memory");
    }

    // Small files reserve only their own size: 4 MB chunks with a 1 MB memory limit must still finish
    #[tokio::test]
    async fn small_files_reserve_only_their_size() {
        let server = start_server(&[201]).await;
        let dir = TempDir::new();
        for i in 0..20 {
            dir.file(&format!("f{i}"), 512);
        }
        let mut config = test_config(dir.path(), server.url);
        config.data_read_size_mb = 4;
        config.max_memory_used_mb = 1;

        let r = run(dir.entries(), config).await;
        r.result.unwrap();
        assert_eq!(server.requests(), 20);
        assert_eq!(r.reader.total_chunks_read.load(Ordering::Relaxed), 20);
        assert_eq!(r.reader.memory_waits.load(Ordering::Relaxed), 0); // 20 x 512 B fits easily
    }

    // One reader, one uploader, channel of one: the smallest setup must not deadlock
    #[tokio::test]
    async fn smallest_settings_still_finish() {
        let server = start_server(&[201]).await;
        let dir = TempDir::new();
        for i in 0..5 {
            dir.file(&format!("f{i}"), MIB + 10);
        }
        let mut config = test_config(dir.path(), server.url);
        config.reader_threads = 1;
        config.reader_channel_limit = 1;
        config.uploader_threads = 1;

        let r = run(dir.entries(), config).await;
        r.result.unwrap();
        assert_eq!(server.requests(), 10);
    }

    #[tokio::test]
    async fn more_files_than_reader_threads_all_get_read() {
        let server = start_server(&[201]).await;
        let dir = TempDir::new();
        for i in 0..100 {
            dir.file(&format!("f{i}"), 100);
        }
        let mut config = test_config(dir.path(), server.url);
        config.reader_threads = 3;

        let r = run(dir.entries(), config).await;
        r.result.unwrap();
        assert_eq!(r.reader.completed_files.load(Ordering::Relaxed), 100);
        assert_eq!(server.requests(), 100);
    }

    // A failed upload is counted and logged. It does not stop the run (the upload task's own error is ignored)
    #[tokio::test]
    async fn upload_failure_is_counted_and_the_run_continues() {
        let server = start_server(&[403, 201]).await;
        let dir = TempDir::new();
        dir.file("a", 10);
        dir.file("b", 10);

        let mut config = test_config(dir.path(), server.url);
        config.uploader_threads = 1; // one at a time, so the first request gets the 403
        let r = run(dir.entries(), config).await;

        r.result.unwrap();
        assert_eq!(r.uploader.failed_uploads.load(Ordering::Relaxed), 1);
        assert_eq!(r.uploader.total_upload_chunks.load(Ordering::Relaxed), 1);
        assert_eq!(server.requests(), 2);
    }
}
