use crate::stats::{*, common::{add_wait, mib, per}};
use std::{sync::atomic::{AtomicU64, Ordering}, time::Duration};

#[test]
fn mib_converts_bytes() {
    assert_eq!(mib(0), 0.0);
    assert_eq!(mib(1024 * 1024), 1.0);
    assert_eq!(mib(3 * 1024 * 1024 / 2), 1.5);
}

#[test]
fn per_never_divides_by_zero() {
    assert_eq!(per(10.0, 0), 0.0);
    assert_eq!(per(10.0, 4), 2.5);
}

#[test]
fn add_wait_counts_only_real_waits() {
    let (time, count) = (AtomicU64::new(0), AtomicU64::new(0));
    add_wait(&time, &count, None);
    assert_eq!((time.load(Ordering::Relaxed), count.load(Ordering::Relaxed)), (0, 0));

    add_wait(&time, &count, Some(Duration::from_millis(5)));
    add_wait(&time, &count, Some(Duration::from_millis(7)));
    assert_eq!(time.load(Ordering::Relaxed), 12_000_000);
    assert_eq!(count.load(Ordering::Relaxed), 2);
}

#[test]
fn reader_stats_add_up() {
    let stats = ReaderStats::default();
    stats.record_read(1000, Duration::from_millis(10));
    stats.record_read(500, Duration::from_millis(20));
    stats.record_file_completed();
    stats.record_file_failed();
    stats.record_file_failed();
    stats.record_memory_wait(Some(Duration::from_secs(1)));
    stats.record_memory_wait(None);
    stats.record_channel_send_wait(None);
    stats.record_waiting_reader_slot(Some(Duration::from_secs(2)));

    assert_eq!(stats.total_bytes_read.load(Ordering::Relaxed), 1500);
    assert_eq!(stats.total_chunks_read.load(Ordering::Relaxed), 2);
    assert_eq!(stats.read_time_ns.load(Ordering::Relaxed), 30_000_000);
    assert_eq!(stats.completed_files.load(Ordering::Relaxed), 1);
    assert_eq!(stats.failed_files.load(Ordering::Relaxed), 2);
    assert_eq!(stats.memory_waits.load(Ordering::Relaxed), 1);
    assert_eq!(stats.channel_send_waits.load(Ordering::Relaxed), 0);
    assert_eq!(stats.reader_slot_waits.load(Ordering::Relaxed), 1);
}

#[test]
fn uploader_stats_add_up() {
    let stats = UploaderStats::default();
    stats.record_upload(2000);
    stats.record_upload(1000);
    stats.record_upload_failure();
    stats.record_network_call(100, Duration::from_millis(40), 1);
    stats.record_limiter_wait(Some(Duration::from_millis(10)), 1);
    stats.record_limiter_wait(None, 1);
    stats.record_waiting_upload_slot(None, 1);

    assert_eq!(stats.total_bytes_uploaded.load(Ordering::Relaxed), 3000);
    assert_eq!(stats.total_upload_chunks.load(Ordering::Relaxed), 2);
    assert_eq!(stats.failed_uploads.load(Ordering::Relaxed), 1);
    assert_eq!(stats.total_network_call_time_ns.load(Ordering::Relaxed), 40_000_000);
    assert_eq!(stats.limiter_waits.load(Ordering::Relaxed), 1);
    assert_eq!(stats.upload_slot_waits.load(Ordering::Relaxed), 0);
}

// Printing with nothing recorded (zero chunks, zero time, zero threads) must not panic or divide by zero
#[test]
fn printing_empty_stats_does_not_panic() {
    ScannerStats::default().print("dir");
    ReaderStats::default().print();
    UploaderStats::default().print();
}

#[test]
fn printing_filled_stats_does_not_panic() {
    let scanner = ScannerStats::default();
    scanner.record_directory_found();
    scanner.record_file_sent(100, Some(Duration::from_secs(1)));
    scanner.record_directory_send_wait(None);
    scanner.record_free_thread_wait(Duration::from_secs(5), true); // more than the total
    scanner.print("dir");
}
