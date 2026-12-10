//! Runs one benchmark: the whole pipeline once per iteration, then saves each result.

use std::{
    path::Path,
    sync::{atomic::Ordering, Arc, Mutex},
    time::{Duration, Instant},
};

use super::{results::save_result, Case, Scenario};
use crate::{
    config::Config,
    run_pipeline,
    stats::{ScannerStats, UploaderStats},
};

/// Runs benchmarks one at a time, even without `--test-threads=1`.
static BENCHMARK_LOCK: Mutex<()> = Mutex::new(());

/// What one run measured. Scan, read and upload overlap, so there is one total time.
#[derive(Default)]
pub(super) struct Measurement {
    pub(super) files: usize,
    pub(super) total_bytes: u64,
    pub(super) total: Duration,
}

impl Measurement {
    /// Throughput in megabits per second.
    pub(super) fn mbps(&self) -> f64 {
        per_second(self.total_bytes as f64 * 8.0 / 1_000_000.0, self.total)
    }

    pub(super) fn files_per_sec(&self) -> f64 {
        per_second(self.files as f64, self.total)
    }
}

fn per_second(amount: f64, elapsed: Duration) -> f64 {
    let secs = elapsed.as_secs_f64();
    if secs > 0.0 { amount / secs } else { 0.0 }
}

/// Number of runs per test, from `BENCH_ITERATIONS` (default 1).
fn iterations() -> usize {
    std::env::var("BENCH_ITERATIONS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(1)
}

pub(super) fn run_benchmark(case: Case, scenario: Scenario) {
    // If an earlier benchmark panicked, the lock is poisoned. Carry on anyway.
    let _lock = BENCHMARK_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let config = Arc::new(Config {
        data_read_size_mb: case.data_read_size_mb,
        reader_threads: case.reader_threads,
        reader_channel_limit: case.reader_channel_limit,
        uploader_threads: case.uploader_threads,
        scanner_threads: case.scanner_threads,
        scanner_channel_limit: case.scanner_channel_limit,
        files_channel_limit: 1024,
        max_memory_used_mb: case.max_memory_used_mb,
        bandwidth_limit_mbps: case.bandwidth_limit_mbps,
        directory: scenario.directory,
        ..Config::new()
    });

    // Same runtime as #[tokio::main]. Building it is not timed.
    let runtime = tokio::runtime::Runtime::new().expect("failed to build tokio runtime");

    let mut failures = Vec::new();
    for iteration in 1..=iterations() {
        let (measurement, error) = runtime.block_on(run_once(Arc::clone(&config)));
        save_result(&case, &scenario, iteration, &measurement, error.as_deref());
        if let Some(e) = error {
            failures.push(format!("iteration {iteration}: {e}"));
        }
    }

    assert!(failures.is_empty(), "{} / {} failed: {failures:?}", case.name, scenario.name);
}

/// Runs the whole pipeline once. On error, returns what was measured so far.
async fn run_once(config: Arc<Config>) -> (Measurement, Option<String>) {
    if !Path::new(config.directory).is_dir() {
        return (Measurement::default(), Some(format!("directory {} does not exist", config.directory)));
    }

    let scanner_stats = Arc::new(ScannerStats::default());
    let uploader_stats = Arc::new(UploaderStats::default());

    let start = Instant::now();
    let outcome = run_pipeline(
        Arc::clone(&config),
        Arc::clone(&scanner_stats),
        Default::default(),
        Arc::clone(&uploader_stats),
    )
    .await;

    let measurement = Measurement {
        files: scanner_stats.total_files.load(Ordering::Relaxed) as usize,
        total_bytes: uploader_stats.total_bytes_uploaded.load(Ordering::Relaxed),
        total: start.elapsed(),
    };
    (measurement, outcome.err().map(|e| format!("pipeline failed: {e}")))
}
