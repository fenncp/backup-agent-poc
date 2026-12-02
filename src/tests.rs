//! Benchmark matrix: read size x thread count x data scenario.
//!
//! These tests are `#[ignore]`d so a plain `cargo test` doesn't start hours of benchmarks.
//! Run them in release mode:
//!
//!   cargo test --release -- --ignored                     # everything (12 cases x 4 scenarios)
//!   cargo test --release case_04 -- --ignored             # one case, all scenarios
//!   cargo test --release s2_10mb -- --ignored             # one scenario, all cases
//!   cargo test --release case_04::s2_10mb -- --ignored    # one cell
//!
//! Each run appends a row to `data/bench_results.csv`. Runs are serialized with a global lock,
//! so parallel test threads can't skew each other's timings.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{config::Config, reader, scanner};

const RESULTS_FILE: &str = "data/bench_results.csv";

static BENCH_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy)]
pub struct Scenario {
    pub name: &'static str,
    pub directory: &'static str,
}

pub const S1_2KB: Scenario = Scenario { name: "2KB x 15k", directory: "../../test-data/Mixed/2KB" };
pub const S2_10MB: Scenario = Scenario { name: "10MB x 1000", directory: "../../test-data/10MB" };
pub const S3_1GB: Scenario = Scenario { name: "1GB x 16", directory: "../../test-data/1GB" };
pub const S4_10GB: Scenario = Scenario { name: "10GB x 16", directory: "../../test-data/10GB" };

struct BenchResult {
    files: usize,
    scan: Duration,
    read_upload: Duration,
    total: Duration,
}

fn run_bench(case: &str, read_size_mb: u64, threads: usize, scenario: Scenario) {
    // Recover from poisoning so one failed benchmark doesn't fail all the later ones.
    let _guard = BENCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let config = Arc::new(Config {
        data_read_size_mb: read_size_mb,
        reader_threads: threads,
        directory: scenario.directory,
        ..Config::new()
    });

    let runtime = tokio::runtime::Runtime::new().expect("failed to build tokio runtime");

    let result = runtime.block_on(async {
        let start = Instant::now();

        let files = scanner::get_files_list(Arc::clone(&config))
            .await
            .unwrap_or_else(|e| panic!("scan of {} failed: {e}", scenario.directory));
        let scan = start.elapsed();
        let file_count = files.len();

        reader::read_and_upload(files, Arc::clone(&config))
            .await
            .unwrap_or_else(|e| panic!("read/upload failed: {e}"));
        let total = start.elapsed();

        BenchResult { files: file_count, scan, read_upload: total - scan, total }
    });

    assert!(result.files > 0, "no files found in {}", scenario.directory);

    record(case, read_size_mb, threads, scenario, &result);
}

fn record(case: &str, read_size_mb: u64, threads: usize, scenario: Scenario, r: &BenchResult) {
    let summary = format!(
        "[BENCH] {case} | read={read_size_mb}MB threads={threads} | {} | files={} | scan={:.2?} read+upload={:.2?} total={:.2?}",
        scenario.name, r.files, r.scan, r.read_upload, r.total
    );
    eprintln!("{summary}");

    let _ = fs::create_dir_all("data");
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(RESULTS_FILE)
        .expect("failed to open results file");

    if file.metadata().map(|m| m.len() == 0).unwrap_or(true) {
        writeln!(
            file,
            "timestamp,case,read_size_mb,threads,scenario,files,scan_secs,read_upload_secs,total_secs"
        )
        .unwrap();
    }

    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    writeln!(
        file,
        "{timestamp},{case},{read_size_mb},{threads},{},{},{:.3},{:.3},{:.3}",
        scenario.name,
        r.files,
        r.scan.as_secs_f64(),
        r.read_upload.as_secs_f64(),
        r.total.as_secs_f64()
    )
    .unwrap();
}

/// Generates a module per case with one test per scenario.
macro_rules! bench_case {
    ($case:ident, read_mb = $read:expr, threads = $threads:expr) => {
        mod $case {
            use super::*;

            #[test]
            #[ignore = "benchmark"]
            fn s1_2kb() {
                run_bench(stringify!($case), $read, $threads, S1_2KB);
            }

            #[test]
            #[ignore = "benchmark"]
            fn s2_10mb() {
                run_bench(stringify!($case), $read, $threads, S2_10MB);
            }

            #[test]
            #[ignore = "benchmark"]
            fn s3_1gb() {
                run_bench(stringify!($case), $read, $threads, S3_1GB);
            }

            #[test]
            #[ignore = "benchmark"]
            fn s4_10gb() {
                run_bench(stringify!($case), $read, $threads, S4_10GB);
            }
        }
    };
}

// Cases I-VI (from the original plan)
bench_case!(case_01, read_mb = 16, threads = 128);
bench_case!(case_02, read_mb = 8, threads = 128);
bench_case!(case_03, read_mb = 4, threads = 128);
bench_case!(case_04, read_mb = 16, threads = 64);
bench_case!(case_05, read_mb = 8, threads = 64);
bench_case!(case_06, read_mb = 4, threads = 64);

// Cases VII-XII: extend the thread axis both ways
bench_case!(case_07, read_mb = 16, threads = 256);
bench_case!(case_08, read_mb = 8, threads = 256);
bench_case!(case_09, read_mb = 4, threads = 256);
bench_case!(case_10, read_mb = 16, threads = 32);
bench_case!(case_11, read_mb = 8, threads = 32);
bench_case!(case_12, read_mb = 4, threads = 32);
