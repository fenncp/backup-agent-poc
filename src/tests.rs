//! Benchmark matrix: read size x thread count x data scenario.
//!
//! These tests are `#[ignore]`d so a plain `cargo test` doesn't start hours of benchmarks.
//! Run them in release mode with one test thread, so they run in a fixed (alphabetical) order:
//!
//!   cargo test --release -- --ignored --test-threads=1                   # all 12 cases x 4 scenarios
//!   cargo test --release case_04 -- --ignored --test-threads=1           # one case, all scenarios
//!   cargo test --release s2_10mb -- --ignored --test-threads=1           # one scenario, all cases
//!   BENCH_ITERATIONS=3 cargo test --release case_04::s2_10mb -- --ignored  # one cell, 3 runs
//!
//! Each run appends a row to `data/bench_results.csv` (status=error rows too). If the file's header
//! doesn't match the current schema, the old file is renamed aside rather than mixed with new rows.
//!
//! Page cache: iteration 1 of a cell may hit a cold-ish cache, and later iterations (and later
//! cases reading the same scenario) are likely warm. Datasets bigger than RAM (10GB x 16 = 160 GB)
//! can't be fully cached. Compare medians per cell, and don't treat iteration 1 as a verified
//! cold-cache run.

use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{config::Config, reader, scanner};

const RESULTS_FILE: &str = "data/bench_results.csv";
const CSV_HEADER: &str = "timestamp,case,read_size_mb,threads,scenario,iteration,status,files,total_bytes,\
scan_secs,read_upload_secs,total_secs,mb_per_sec,files_per_sec,error";

/// Serializes benchmarks even if someone forgets `--test-threads=1`.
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

#[derive(Default)]
struct BenchResult {
    files: usize,
    total_bytes: u64,
    scan: Duration,
    read_upload: Duration,
}

impl BenchResult {
    fn total(&self) -> Duration {
        self.scan + self.read_upload
    }

    /// Throughput of the read+upload stage (scan excluded).
    fn mb_per_sec(&self) -> f64 {
        rate(self.total_bytes as f64 / (1024.0 * 1024.0), self.read_upload)
    }

    fn files_per_sec(&self) -> f64 {
        rate(self.files as f64, self.read_upload)
    }
}

fn rate(amount: f64, elapsed: Duration) -> f64 {
    let secs = elapsed.as_secs_f64();
    if secs > 0.0 { amount / secs } else { 0.0 }
}

fn iterations() -> usize {
    std::env::var("BENCH_ITERATIONS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(1)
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

    // One runtime per cell, built the same way as #[tokio::main]; its startup isn't timed.
    let runtime = tokio::runtime::Runtime::new().expect("failed to build tokio runtime");

    let mut failures = Vec::new();
    for iteration in 1..=iterations() {
        let (result, error) = runtime.block_on(run_once(Arc::clone(&config)));
        record(case, read_size_mb, threads, scenario, iteration, &result, error.as_deref());
        if let Some(e) = error {
            failures.push(format!("iteration {iteration}: {e}"));
        }
    }

    assert!(failures.is_empty(), "{case} / {} failed: {failures:?}", scenario.name);
}

/// Runs scan + read/upload once. On failure, returns whatever was measured before the error.
async fn run_once(config: Arc<Config>) -> (BenchResult, Option<String>) {
    let mut result = BenchResult::default();

    let start = Instant::now();
    let files = match scanner::get_files_list(Arc::clone(&config)).await {
        Ok(files) => files,
        Err(e) => {
            result.scan = start.elapsed();
            return (result, Some(format!("scan of {} failed: {e}", config.directory)));
        }
    };
    result.scan = start.elapsed();
    result.files = files.len();

    if files.is_empty() {
        return (result, Some(format!("no files found in {}", config.directory)));
    }

    // Byte count for throughput, computed between the two timed stages so it isn't timed.
    result.total_bytes = files
        .iter()
        .filter_map(|entry| entry.metadata().ok())
        .map(|m| m.len())
        .sum();

    let start = Instant::now();
    let outcome = reader::read_and_upload(files, Arc::clone(&config)).await;
    result.read_upload = start.elapsed();

    let error = outcome.err().map(|e| format!("read/upload failed: {e}"));
    (result, error)
}

fn record(
    case: &str,
    read_size_mb: u64,
    threads: usize,
    scenario: Scenario,
    iteration: usize,
    r: &BenchResult,
    error: Option<&str>,
) {
    let status = if error.is_some() { "error" } else { "ok" };

    eprintln!(
        "[BENCH] {case} #{iteration} | read={read_size_mb}MB threads={threads} | {} | {status} | \
         files={} bytes={} | scan={:.2?} read+upload={:.2?} total={:.2?} | {:.1} MB/s {:.1} files/s{}",
        scenario.name,
        r.files,
        r.total_bytes,
        r.scan,
        r.read_upload,
        r.total(),
        r.mb_per_sec(),
        r.files_per_sec(),
        error.map(|e| format!(" | {e}")).unwrap_or_default(),
    );

    let mut file = open_results_file();
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    writeln!(
        file,
        "{timestamp},{case},{read_size_mb},{threads},{},{iteration},{status},{},{},{:.3},{:.3},{:.3},{:.2},{:.2},{}",
        csv_field(scenario.name),
        r.files,
        r.total_bytes,
        r.scan.as_secs_f64(),
        r.read_upload.as_secs_f64(),
        r.total().as_secs_f64(),
        r.mb_per_sec(),
        r.files_per_sec(),
        csv_field(error.unwrap_or("")),
    )
    .expect("failed to write benchmark result");
}

/// Opens the results file for appending, writing the header if needed. If the existing file's
/// header doesn't match the current schema, it's renamed aside so the two schemas don't mix.
fn open_results_file() -> File {
    let path = Path::new(RESULTS_FILE);
    fs::create_dir_all(path.parent().unwrap()).expect("failed to create data directory");

    if path.exists() {
        let existing_header = File::open(path)
            .ok()
            .and_then(|f| BufReader::new(f).lines().next())
            .and_then(|line| line.ok());

        if existing_header.as_deref() != Some(CSV_HEADER) {
            let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
            let rotated = path.with_file_name(format!("bench_results.old-{timestamp}.csv"));
            fs::rename(path, &rotated).expect("failed to rotate old results file");
        }
    }

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("failed to open results file");

    if file.metadata().map(|m| m.len() == 0).unwrap_or(true) {
        writeln!(file, "{CSV_HEADER}").expect("failed to write CSV header");
    }

    file
}

/// Quotes a CSV field if it contains a comma, quote, or newline (RFC 4180).
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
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

#[test]
fn csv_field_escapes_special_characters() {
    assert_eq!(csv_field("2KB x 15k"), "2KB x 15k");
    assert_eq!(csv_field("a,b"), "\"a,b\"");
    assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_field("line\nbreak"), "\"line\nbreak\"");
}
