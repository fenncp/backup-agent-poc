// Helpers shared by the unit tests: a temp directory and a tiny local HTTP server.
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use crate::config::Config;

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("backup-upload-test-{}-{n}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    // Creates a file (and its parent folders) with `size` bytes
    pub fn file(&self, relative: &str, size: usize) -> PathBuf {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![7u8; size]).unwrap();
        path
    }

    pub fn dir(&self, relative: &str) -> PathBuf {
        let path = self.0.join(relative);
        fs::create_dir_all(&path).unwrap();
        path
    }

    // The files directly in this folder, as the scanner would send them
    pub fn jobs(&self) -> Vec<crate::FileJob> {
        fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().unwrap().is_file())
            .map(|e| crate::FileJob { path: e.path().into() })
            .collect()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn leak<T: ?Sized>(value: Box<T>) -> &'static T {
    Box::leak(value)
}

// Small, fast settings for tests. `url` becomes the only upload target.
pub fn test_config(directory: &Path, url: &'static str) -> Config {
    Config {
        scanner_threads: 4,
        scanner_channel_limit: 2,
        scanner_to_reader_channel_limit: 64,
        chunk_read_size_kb: 1024,
        reader_threads: 8,
        reader_to_uploader_channel_limit: 4,
        uploader_threads: 4,
        upload_enabled: true,
        batch_uploads: false,
        bag_size_kb: 512,
        tokio_fs_reader: false,
        brief_stats: false,
        max_memory_used_mb: 16,
        bandwidth_limit_mbps: 100_000,
        directory: leak(directory.to_str().unwrap().to_string().into_boxed_str()),
        sas_url_pool: leak(vec![url].into_boxed_slice()),
    }
}

pub struct TestServer {
    pub url: &'static str,
    pub requests: Arc<AtomicU64>,
    pub bytes: Arc<AtomicU64>,
}

impl TestServer {
    pub fn requests(&self) -> u64 {
        self.requests.load(Ordering::Relaxed)
    }

    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
}

// Answers the Nth request with `statuses[N]` (the last status repeats).
pub async fn start_server(statuses: &'static [u16]) -> TestServer {
    start_server_with_delay(statuses, std::time::Duration::ZERO).await
}

// Same, but waits `delay` before each reply (to imitate network latency).
pub async fn start_server_with_delay(statuses: &'static [u16], delay: std::time::Duration) -> TestServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(AtomicU64::new(0));
    let bytes = Arc::new(AtomicU64::new(0));

    let (requests_clone, bytes_clone) = (requests.clone(), bytes.clone());
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let (requests, bytes) = (requests_clone.clone(), bytes_clone.clone());
            tokio::spawn(async move {
                let mut buf: Vec<u8> = Vec::new();
                let mut tmp = vec![0u8; 64 * 1024];
                loop {
                    // Read the headers
                    let header_end = loop {
                        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break p;
                        }
                        match socket.read(&mut tmp).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => buf.extend_from_slice(&tmp[..n]),
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..header_end]).to_lowercase();
                    let len: usize = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0);

                    // Read the body
                    let total = header_end + 4 + len;
                    while buf.len() < total {
                        match socket.read(&mut tmp).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => buf.extend_from_slice(&tmp[..n]),
                        }
                    }
                    buf.drain(..total);

                    bytes.fetch_add(len as u64, Ordering::Relaxed);
                    let i = requests.fetch_add(1, Ordering::Relaxed) as usize;
                    let status = statuses[i.min(statuses.len() - 1)];
                    if !delay.is_zero() {
                        tokio::time::sleep(delay).await;
                    }
                    let reply = format!("HTTP/1.1 {status} X\r\nContent-Length: 0\r\n\r\n");
                    if socket.write_all(reply.as_bytes()).await.is_err() {
                        return;
                    }
                }
            });
        }
    });

    TestServer {
        url: leak(format!("http://127.0.0.1:{port}/blob").into_boxed_str()),
        requests,
        bytes,
    }
}
