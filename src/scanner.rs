
use std::{
    collections::VecDeque, fs, io, path::PathBuf, sync::Arc, time::{Duration, Instant},
};
use thiserror::Error;
use tokio::{
    sync::mpsc::{self, Sender}, task::{JoinError, JoinSet},
};
use crate::{config::Config, stats::ScannerStats, FileJob};


#[derive(Debug, Error)]
pub enum ScannerError {
    #[error("File operation failed: {0}")]
    FileError(#[from] io::Error),

    #[error("Tokio Error: {0}")]
    TokioError(#[from] JoinError),
}

// Sends each file to `files_tx` as soon as it is found. The channel closes when the scan ends.
pub async fn scan_files(
    config: Arc<Config>,
    stats: Arc<ScannerStats>,
    files_tx: Sender<FileJob>,
) -> Result<(), ScannerError> {
    // The root is just the first pending directory; the loop below schedules it
    let mut pending_dirs = VecDeque::from([PathBuf::from(config.directory)]);
    let mut tasks: JoinSet<io::Result<()>> = JoinSet::new();
    let (scanner_tx, mut scanner_rx) = mpsc::channel::<PathBuf>(config.scanner_channel_limit);

    let (mut waiting_thread, mut waiting_idle) = (Duration::ZERO, Duration::ZERO);

    loop {
        // Collect available directory messages first, so they can be scheduled right away
        while let Ok(directory) = scanner_rx.try_recv() {
            pending_dirs.push_back(directory);
        }

        // Schedule pending directories
        while tasks.len() < config.scanner_threads {
            let Some(directory) = pending_dirs.pop_back() else {
                break;
            };
            let scanner_tx = scanner_tx.clone();
            let files_tx = files_tx.clone();
            let stats_clone = Arc::clone(&stats);
            tasks.spawn_blocking(move || {
                scan_directory(directory, scanner_tx, files_tx, stats_clone)
            });
        }

        if tasks.is_empty() && pending_dirs.is_empty() {
            break;
        }

        // Waiting = time in select! minus the work done when a result arrives.
        // Directories are queued but every thread is busy: waiting for a free thread.
        let dirs_waiting = !pending_dirs.is_empty();
        let step = Instant::now();
        let mut waited = Duration::ZERO;

        tokio::select! {
            // New directory discovered
            Some(directory) = scanner_rx.recv() => {
                waited = step.elapsed();
                pending_dirs.push_back(directory);
            }

            // Scanning task completed
            Some(result) = tasks.join_next(), if !tasks.is_empty() => {
                waited = step.elapsed();

                // A directory that can't be read (Ok(Err)) is skipped
                if let Err(e) = result {
                    return Err(e.into());
                }
            }
        }

        if dirs_waiting {
            waiting_thread += waited;
        } else {
            waiting_idle += waited;
        }
    }
    stats.record_coordinator(waiting_thread, waiting_idle);

    Ok(())
}

// Synchronous function, runs on a blocking thread
fn scan_directory(
    directory: PathBuf,
    scanner_tx: Sender<PathBuf>,
    files_tx: Sender<FileJob>,
    stats: Arc<ScannerStats>,
) -> io::Result<()> {
    let mut total_files: u64 = 0;

    for entry in fs::read_dir(&directory)
        .inspect_err(|e| eprintln!("Failed to Read A Dir({:?}): {e}", directory.file_name()))? {
        let entry = entry?;
        let file_type = entry.file_type()?;

        if file_type.is_dir() {
            let start = Instant::now();
            // Blocking send from a blocking thread
            scanner_tx.blocking_send(entry.path())
                .map_err(|_| io::Error::other("Channel closed"))?;
            stats.record_directory_send(start.elapsed());
        } else if file_type.is_file() {
            total_files += 1;
            let job = FileJob { path: entry.path().into(), size: entry.metadata()?.len() };
            let start = Instant::now();
            files_tx
                .blocking_send(job)
                .map_err(|_| io::Error::other("Files channel closed"))?;
            stats.record_file_send(start.elapsed());
        }
    }
    stats.record_directory_scan(total_files);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::support::{TempDir, test_config};
    use std::{collections::BTreeSet, sync::atomic::Ordering};

    // Collects every file into a list
    async fn get_files_list(
        config: Arc<Config>,
        stats: Arc<ScannerStats>,
    ) -> Result<Vec<FileJob>, ScannerError> {
        let (files_tx, mut files_rx) = mpsc::channel::<FileJob>(config.files_channel_limit);

        let collect = async {
            let mut files_list = Vec::new();
            while let Some(file) = files_rx.recv().await {
                files_list.push(file);
            }
            files_list
        };

        let (result, files_list) = tokio::join!(scan_files(config, stats, files_tx), collect);
        result?;
        Ok(files_list)
    }

    async fn scan(dir: &TempDir, threads: usize, channel: usize) -> (Vec<FileJob>, Arc<ScannerStats>) {
        let mut config = test_config(dir.path(), "http://unused");
        config.scanner_threads = threads;
        config.scanner_channel_limit = channel;
        let stats = Arc::new(ScannerStats::default());
        // A timeout turns a deadlock into a failure
        let files = tokio::time::timeout(
            Duration::from_secs(30),
            get_files_list(Arc::new(config), stats.clone()),
        )
        .await
        .expect("scanner hung")
        .unwrap();
        (files, stats)
    }

    fn names(files: &[FileJob]) -> BTreeSet<String> {
        files.iter().map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }

    #[tokio::test]
    async fn finds_files_in_nested_folders() {
        let dir = TempDir::new();
        dir.file("a.txt", 1);
        dir.file("x/b.txt", 1);
        dir.file("x/y/c.txt", 1);
        dir.file("z/d.txt", 1);

        let (files, stats) = scan(&dir, 4, 2).await;

        assert_eq!(names(&files), BTreeSet::from(["a.txt", "b.txt", "c.txt", "d.txt"].map(String::from)));
        assert_eq!(stats.total_files.load(Ordering::Relaxed), 4);
        assert_eq!(stats.directories_sent.load(Ordering::Relaxed), 3); // x, x/y, z (root is not sent)
    }

    #[tokio::test]
    async fn empty_root_gives_no_files() {
        let dir = TempDir::new();
        let (files, stats) = scan(&dir, 4, 2).await;
        assert!(files.is_empty());
        assert_eq!(stats.directories_sent.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn empty_folders_and_empty_files_are_handled() {
        let dir = TempDir::new();
        dir.dir("empty/also-empty");
        dir.file("zero.bin", 0);

        let (files, _) = scan(&dir, 4, 2).await;
        assert_eq!(names(&files), BTreeSet::from(["zero.bin".to_string()]));
    }

    #[tokio::test]
    async fn missing_root_is_not_an_error_and_finds_nothing() {
        let dir = TempDir::new();
        let missing = dir.path().join("does-not-exist");
        let config = Arc::new(test_config(&missing, "http://unused"));
        let files = get_files_list(config, Arc::new(ScannerStats::default())).await.unwrap();
        assert!(files.is_empty());
    }

    #[tokio::test]
    async fn one_thread_and_channel_of_one_does_not_deadlock() {
        let dir = TempDir::new();
        for i in 0..30 {
            dir.file(&format!("d{i}/sub{i}/f.txt"), 1);
        }
        let (files, stats) = scan(&dir, 1, 1).await;
        assert_eq!(files.len(), 30);
        assert_eq!(stats.directories_sent.load(Ordering::Relaxed), 60);
    }

    #[tokio::test]
    async fn more_threads_than_folders_works() {
        let dir = TempDir::new();
        dir.file("a/f.txt", 1);
        let (files, _) = scan(&dir, 64, 1).await;
        assert_eq!(files.len(), 1);
    }

    #[tokio::test]
    async fn deep_and_wide_tree_finds_every_file_once() {
        let dir = TempDir::new();
        let mut expected = BTreeSet::new();
        for i in 0..20 {
            for j in 0..10 {
                let name = format!("f_{i}_{j}.bin");
                dir.file(&format!("w{i}/n{j}/n2/{name}"), 1);
                expected.insert(name);
            }
        }
        let (files, _) = scan(&dir, 8, 2).await;
        assert_eq!(files.len(), 200); // no duplicates
        assert_eq!(names(&files), expected);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symlinks_are_skipped() {
        let dir = TempDir::new();
        let real = dir.file("real.txt", 1);
        std::os::unix::fs::symlink(&real, dir.path().join("link.txt")).unwrap();
        std::os::unix::fs::symlink(dir.path(), dir.path().join("loop")).unwrap(); // would loop forever if followed

        let (files, _) = scan(&dir, 4, 2).await;
        assert_eq!(names(&files), BTreeSet::from(["real.txt".to_string()]));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unreadable_folder_is_skipped_and_the_rest_is_scanned() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new();
        dir.file("ok/a.txt", 1);
        let locked = dir.dir("locked");
        dir.file("locked/b.txt", 1);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let can_still_read = fs::read_dir(&locked).is_ok(); // true when running as root

        let (files, _) = scan(&dir, 4, 2).await;
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        let expected = if can_still_read { 2 } else { 1 };
        assert_eq!(files.len(), expected);
    }

    #[test]
    fn coordinator_times_are_recorded() {
        let stats = ScannerStats::default();
        stats.record_coordinator(Duration::from_secs(2), Duration::from_secs(3));
        assert_eq!(stats.coord_waiting_ns.load(Ordering::Relaxed), 2_000_000_000);
        assert_eq!(stats.coord_idle_ns.load(Ordering::Relaxed), 3_000_000_000);
    }
}
