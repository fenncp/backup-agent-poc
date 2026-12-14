use crate::{stats::UploaderStats, tests::support::start_server, uploader::*};
use std::{sync::atomic::Ordering, time::Duration};
use tokio::time::{sleep, Instant};

// 8 Mbps = 1,000,000 bytes per second
#[tokio::test(start_paused = true)]
async fn limiter_first_call_is_free_and_next_waits_for_its_slot() {
    let limiter = BandwidthLimiter::new(8);
    assert_eq!(limiter.acquire(100_000).await, None); // reserves 0.1s
    let waited = limiter.acquire(100_000).await.expect("should wait");
    assert!(waited >= Duration::from_millis(99) && waited <= Duration::from_millis(101), "{waited:?}");
}

#[tokio::test(start_paused = true)]
async fn limiter_queues_many_calls_one_after_another() {
    let limiter = BandwidthLimiter::new(8);
    let start = Instant::now();
    for _ in 0..5 {
        limiter.acquire(100_000).await;
    }
    // 5 calls of 0.1s: the 5th starts at 0.4s
    let took = start.elapsed();
    assert!(took >= Duration::from_millis(399) && took <= Duration::from_millis(401), "{took:?}");
}

#[tokio::test(start_paused = true)]
async fn limiter_zero_bytes_never_waits() {
    let limiter = BandwidthLimiter::new(8);
    assert_eq!(limiter.acquire(0).await, None);
    assert_eq!(limiter.acquire(0).await, None);
}

#[tokio::test(start_paused = true)]
async fn limiter_is_free_again_after_idle_time() {
    let limiter = BandwidthLimiter::new(8);
    limiter.acquire(1_000_000).await; // slot of 1s
    sleep(Duration::from_secs(5)).await;
    assert_eq!(limiter.acquire(100_000).await, None);
}

#[tokio::test]
async fn upload_succeeds_and_records_the_call() {
    let server = start_server(&[201]).await;
    let uploader = Uploader::new(2, 100_000, true).unwrap();
    let stats = UploaderStats::default();

    uploader.upload_chunks(server.url, vec![1u8; 5000], &stats).await.unwrap();

    assert_eq!(server.requests(), 1);
    assert_eq!(server.bytes(), 5000);
    assert!(stats.total_network_call_time_ns.load(Ordering::Relaxed) > 0);
}

#[tokio::test]
async fn empty_chunk_uploads() {
    let server = start_server(&[201]).await;
    let uploader = Uploader::new(2, 100_000, true).unwrap();
    uploader.upload_chunks(server.url, vec![], &UploaderStats::default()).await.unwrap();
    assert_eq!((server.requests(), server.bytes()), (1, 0));
}

#[tokio::test]
async fn error_status_fails_once() {
    let server = start_server(&[403]).await;
    let uploader = Uploader::new(2, 100_000, true).unwrap();
    let err = uploader.upload_chunks(server.url, vec![1u8; 10], &UploaderStats::default()).await.unwrap_err();
    assert!(matches!(err, UploaderError::ClientError(_)));
    assert_eq!(server.requests(), 1);
}

#[tokio::test]
async fn unreachable_server_fails() {
    let uploader = Uploader::new(2, 100_000, true).unwrap();
    // Port 1 is closed: connection refused
    let result = uploader.upload_chunks("http://127.0.0.1:1/blob", vec![1u8; 10], &UploaderStats::default()).await;
    assert!(matches!(result, Err(UploaderError::ClientError(_))));
}

#[tokio::test]
async fn bandwidth_wait_is_recorded_separately_from_the_call() {
    let server = start_server(&[201]).await;
    // 8 Mbps: a 200,000 byte chunk takes 0.2s of limiter time, so the 2nd upload waits
    let uploader = Uploader::new(2, 8, true).unwrap();
    let stats = UploaderStats::default();
    uploader.upload_chunks(server.url, vec![1u8; 200_000], &stats).await.unwrap();
    uploader.upload_chunks(server.url, vec![1u8; 200_000], &stats).await.unwrap();

    assert_eq!(stats.limiter_waits.load(Ordering::Relaxed), 1);
    let limiter_wait = stats.limiter_wait_ns.load(Ordering::Relaxed);
    assert!(limiter_wait > 100_000_000, "limiter wait too small: {limiter_wait}ns");
    // The HTTP calls to localhost are far faster than the limiter wait
    assert!(stats.total_network_call_time_ns.load(Ordering::Relaxed) < limiter_wait);
}
