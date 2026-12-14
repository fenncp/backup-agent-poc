use crate::{
    config::Config,
    reader::*,
    stats::{ReaderStats, UploaderStats},
    tests::support::{TempDir, start_server, test_config},
    uploader::{upload_files, Uploader},
    FileJob,
};
use std::{sync::{atomic::Ordering, Arc}, time::Duration};
use tokio::sync::{mpsc, Semaphore};

const MIB: usize = 1024 * 1024;

struct Run {
    result: Result<(), ReaderError>,
    reader: Arc<ReaderStats>,
    uploader: Arc<UploaderStats>,
}

// Feeds the files to the reader stage and the chunks to the uploader stage (no scanner)
async fn run(files: Vec<FileJob>, config: Config) -> Run {
    let reader = Arc::new(ReaderStats::default());
    let uploader = Arc::new(UploaderStats::default());
    let config = Arc::new(config);
    let (files_tx, files_rx) = mpsc::channel(config.scanner_to_reader_channel_limit);
    let (chunks_tx, chunks_rx) = mpsc::channel(config.reader_to_uploader_channel_limit);
    let client = Arc::new(Uploader::new(config.uploader_threads, config.bandwidth_limit_mbps, config.upload_enabled).unwrap());
    let memory = Arc::new(Semaphore::new(config.max_memory_used_mb * 1024 * 1024));

    let feed = async move {
        for job in files {
            let _ = files_tx.send(job).await;
        }
    };
    let stages = async {
        let (_, read, uploaded) = tokio::join!(
            feed,
            read_files(files_rx, chunks_tx, Arc::clone(&config), memory, reader.clone()),
            upload_files(chunks_rx, Arc::clone(&config), client, uploader.clone()),
        );
        read?;
        uploaded?;
        Ok::<(), ReaderError>(())
    };
    // A timeout turns a deadlock into a failure
    let result = tokio::time::timeout(Duration::from_secs(60), stages).await.expect("reader stage hung");
    Run { result, reader, uploader }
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

    let r = run(dir.jobs(), test_config(dir.path(), server.url)).await;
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
async fn file_deleted_after_scan_is_counted_as_failed_and_others_continue() {
    let server = start_server(&[201]).await;
    let dir = TempDir::new();
    let gone = dir.file("gone", 10);
    dir.file("stays", 10);
    let entries = dir.jobs();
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

    let r = run(dir.jobs(), test_config(dir.path(), server.url)).await;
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

    let r = run(dir.jobs(), config).await;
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
    config.chunk_read_size_kb = 4096;
    config.max_memory_used_mb = 1;

    let r = run(dir.jobs(), config).await;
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
    config.reader_to_uploader_channel_limit = 1;
    config.uploader_threads = 1;

    let r = run(dir.jobs(), config).await;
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

    let r = run(dir.jobs(), config).await;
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
    let r = run(dir.jobs(), config).await;

    r.result.unwrap();
    assert_eq!(r.uploader.failed_uploads.load(Ordering::Relaxed), 1);
    assert_eq!(r.uploader.total_upload_chunks.load(Ordering::Relaxed), 1);
    assert_eq!(server.requests(), 2);
}
