use crate::{config::Config, downloader::download_file, run_backup, stats::Stats, tests::support::{leak, test_config}};
use std::{fs, path::Path, sync::{atomic::Ordering, Arc}};

// These upload to and download from the real Azure URLs, so they are ignored by default:
//   cargo test --release -- --ignored upload_then_download

// Uploads one file of `size` bytes to `urls`, downloads it back and compares the two files.
// The files stay in data/upload_test/<name>/ so you can look at them
async fn upload_then_download(name: &str, urls: &'static [&'static str], size: usize, expected_chunks: usize) {
    // Numbered lines, so you can read the files and chunks joined in the wrong order would differ
    let mut content: Vec<u8> = (0..size / 20 + 1).map(|i| format!("line {i:07} of file\n")).collect::<String>().into_bytes();
    content.truncate(size);
    let dir = Path::new("data/upload_test").join(name);
    let _ = fs::remove_dir_all(&dir);
    // The scanner reads files/, so the downloaded file next to it is never uploaded
    fs::create_dir_all(dir.join("files")).unwrap();
    let original = dir.join("files/original");
    fs::write(&original, &content).unwrap();

    let mut config = test_config(&dir.join("files"), "");
    config.sas_url_pool = urls;
    let stats = Stats::default();
    run_backup(Arc::new(config), stats.clone()).await.unwrap();

    let chunks = stats.uploader.total_upload_chunks.load(Ordering::Relaxed) as usize;
    assert_eq!(stats.uploader.failed_uploads.load(Ordering::Relaxed), 0);
    assert_eq!(chunks, expected_chunks);
    assert!(chunks <= urls.len(), "chunks would overwrite each other");

    let downloaded = dir.join("downloaded");
    download_file(urls, chunks, &downloaded).await;
    assert!(fs::read(original).unwrap() == fs::read(downloaded).unwrap());
}

// 1 MB chunks (see test_config). The two tests use different urls, so they can run together
#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_one_url() {
    let url = leak(vec![Config::new().sas_url_pool[0]].into_boxed_slice());
    upload_then_download("one_url", url, 500 * 1024, 1).await;
}

#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_many_chunks_many_urls() {
    let urls = &Config::new().sas_url_pool[1..];
    upload_then_download("many_urls", urls, 5 * 1024 * 1024 + 123, 6).await;
}
