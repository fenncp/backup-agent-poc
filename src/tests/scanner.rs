use crate::{
    config::Config,
    scanner::scan_files,
    stats::ScannerStats,
    tests::support::{TempDir, test_config},
    FileJob,
};
use std::{collections::BTreeSet, fs, sync::{atomic::Ordering, Arc}, time::Duration};
use tokio::sync::mpsc;

// Collects every file into a list
async fn get_files_list(config: Arc<Config>, stats: Arc<ScannerStats>) -> Vec<FileJob> {
    let (files_tx, mut files_rx) = mpsc::channel::<FileJob>(config.scanner_to_reader_channel_limit);

    let collect = async {
        let mut files_list = Vec::new();
        while let Some(file) = files_rx.recv().await {
            files_list.push(file);
        }
        files_list
    };

    let (_, files_list) = tokio::join!(scan_files(config, files_tx, stats), collect);
    files_list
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
    .expect("scanner hung");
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
    assert_eq!(stats.directories_found.load(Ordering::Relaxed), 3); // x, x/y, z (the root is not counted)
}

#[tokio::test]
async fn empty_root_gives_no_files() {
    let dir = TempDir::new();
    let (files, stats) = scan(&dir, 4, 2).await;
    assert!(files.is_empty());
    assert_eq!(stats.directories_found.load(Ordering::Relaxed), 0);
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
    let files = get_files_list(config, Arc::new(ScannerStats::default())).await;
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
    assert_eq!(stats.directories_found.load(Ordering::Relaxed), 60);
}

#[tokio::test]
async fn more_threads_than_folders_works() {
    let dir = TempDir::new();
    dir.file("a/f.txt", 1);
    let (files, _) = scan(&dir, 64, 2).await;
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
