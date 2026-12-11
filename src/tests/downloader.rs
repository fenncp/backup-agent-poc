use crate::{config::Config, downloader::download_file, run_backup, stats::Stats, tests::support::{leak, test_config}};
use std::{fs, path::Path, sync::{atomic::Ordering, Arc}};
use tokio::sync::Mutex;

// These upload to and download from the real Azure URLs, so they are ignored by default:
//   cargo test --release -- --ignored upload_then_download

const MIB: usize = 1024 * 1024;

// All the tests use the same blobs, so they take turns
static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

// Uploads one file of `size` bytes to `urls`, downloads it back and compares the two files.
// `change_config` changes the test settings (1 MB chunks, 4 uploaders, 16 MB memory, no bandwidth limit).
// The files stay in data/upload_test/<name>/ so you can look at them
async fn upload_then_download(
    name: &str,
    urls: &'static [&'static str],
    size: usize,
    expected_chunks: usize,
    change_config: impl FnOnce(&mut Config),
) {
    let _turn = ONE_AT_A_TIME.lock().await;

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
    change_config(&mut config);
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

fn all_urls() -> &'static [&'static str] {
    Config::new().sas_url_pool
}

#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_one_url() {
    let url = leak(vec![all_urls()[0]].into_boxed_slice());
    upload_then_download("one_url", url, 500 * 1024, 1, |_| {}).await;
}

#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_many_chunks_many_urls() {
    upload_then_download("many_urls", all_urls(), 5 * MIB + 123, 6, |_| {}).await;
}

#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_exact_multiple_of_chunk_size() {
    upload_then_download("exact_multiple", all_urls(), 3 * MIB, 3, |_| {}).await;
}

#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_one_byte_over_a_chunk() {
    upload_then_download("one_byte_over", all_urls(), MIB + 1, 2, |_| {}).await;
}

#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_one_byte_file() {
    upload_then_download("one_byte", all_urls(), 1, 1, |_| {}).await;
}

// The values from config.rs: 2 MB chunks and 32 uploaders
#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_with_the_real_config_values() {
    let real = Config::new();
    upload_then_download("real_config", all_urls(), 15 * MIB + 7, 8, |config| {
        config.chunk_read_size_mb = real.chunk_read_size_mb;
        config.uploader_threads = real.uploader_threads;
        config.reader_threads = real.reader_threads;
        config.max_memory_used_mb = real.max_memory_used_mb;
    })
    .await;
}

// Memory for one chunk only, so the chunks go through one at a time
#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_with_memory_for_one_chunk() {
    upload_then_download("one_chunk_memory", all_urls(), 6 * MIB + 5, 7, |config| config.max_memory_used_mb = 1).await;
}

// 40 Mbps is 5 MB/s, so 5 MB takes about a second
#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_with_a_bandwidth_limit() {
    upload_then_download("bandwidth_limit", all_urls(), 5 * MIB, 5, |config| config.bandwidth_limit_mbps = 40).await;
}

// One uploader and one reader, so nothing runs in parallel
#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_with_one_uploader() {
    upload_then_download("one_uploader", all_urls(), 4 * MIB + 9, 5, |config| {
        config.uploader_threads = 1;
        config.reader_threads = 1;
    })
    .await;
}

// Most chunks the 20 urls can hold (1 chunk per url)
#[tokio::test]
#[ignore = "uses the real Azure urls"]
async fn upload_then_download_as_many_chunks_as_urls() {
    let chunks = all_urls().len();
    upload_then_download("as_many_chunks_as_urls", all_urls(), chunks * MIB - 3, chunks, |_| {}).await;
}
