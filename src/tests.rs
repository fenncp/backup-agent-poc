//! Benchmark matrix: case (read size x threads) x scenario (a test-data collection).
//!
//! Every test is named `tests::<case>::<scenario>`, e.g. `tests::case_04::mixed_2kb`. These tests
//! are `#[ignore]`d, so always pass `--ignored`. Use `--test-threads=1` so they run one at a time
//! in a fixed order. Filters are substring matches; you can give several, plus any number of `--skip`.
//!
//!   cargo test --release -- --ignored --test-threads=1                        # everything
//!   cargo test --release -- --ignored --test-threads=1 case_04                # one case, every scenario
//!   cargo test --release -- --ignored --test-threads=1 case_01 case_04        # several cases
//!   cargo test --release -- --ignored --test-threads=1 flat_10mb              # one scenario, every case
//!   cargo test --release -- --ignored --test-threads=1 flat_ --skip flat_10gb # flat_* except 10GB
//!   cargo test --release -- --ignored --test-threads=1 --skip case_10 --skip mixed_all
//!   cargo test --release -- --ignored --exact tests::case_04::flat_10mb       # exactly one cell
//!   cargo test --release -- --ignored --list                                  # see what a filter selects
//!   BENCH_ITERATIONS=3 cargo test --release -- --ignored --test-threads=1 case_04::flat_10mb
//!
//! Cases and scenarios are both defined in the `bench_matrix!` call at the bottom of this file.
//!
//! Each run appends a row to `data/bench_results.csv` (status=error rows too). If the file's header
//! doesn't match the current schema, the old file is renamed aside rather than mixed with new rows.
//!
//! Page cache: iteration 1 of a cell may hit a cold-ish cache, and later iterations (and later
//! cases reading the same scenario) are likely warm. Datasets bigger than RAM (flat_10gb = 160 GB)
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

/// A test-data collection to benchmark against.
#[derive(Clone, Copy)]
pub struct Scenario {
    pub name: &'static str,
    pub directory: &'static str,
}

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

/// Generates `mod <case> { #[test] fn <scenario>() ... }` for every case x scenario pair.
macro_rules! bench_matrix {
    (
        cases: { $($case:ident => (read_mb: $read:expr, threads: $threads:expr)),* $(,)? },
        scenarios: $scenarios:tt $(,)?
    ) => {
        $( bench_case!($case, $read, $threads, $scenarios); )*
    };
}

macro_rules! bench_case {
    ($case:ident, $read:expr, $threads:expr, { $($scenario:ident => $dir:expr),* $(,)? }) => {
        mod $case {
            use super::*;
            $(
                #[test]
                #[ignore = "benchmark"]
                fn $scenario() {
                    let scenario = Scenario { name: stringify!($scenario), directory: $dir };
                    run_bench(stringify!($case), $read, $threads, scenario);
                }
            )*
        }
    };
}

bench_matrix! {
    cases: {
        // Cases I-VI (from the original plan)
        case_01 => (read_mb: 16, threads: 128),
        case_02 => (read_mb: 8,  threads: 128),
        case_03 => (read_mb: 4,  threads: 128),
        case_04 => (read_mb: 16, threads: 64),
        case_05 => (read_mb: 8,  threads: 64),
        case_06 => (read_mb: 4,  threads: 64),
        // Cases VII-XII: extend the thread axis both ways
        case_07 => (read_mb: 16, threads: 256),
        case_08 => (read_mb: 8,  threads: 256),
        case_09 => (read_mb: 4,  threads: 256),
        case_10 => (read_mb: 16, threads: 32),
        case_11 => (read_mb: 8,  threads: 32),
        case_12 => (read_mb: 4,  threads: 32),
    },
    // Paths are relative to the crate root (where cargo runs tests). Names must not be
    // substrings of each other, so a filter selects exactly one scenario.
    scenarios: {
        // Flat directories with files of a single size
        flat_4kb     => "../../test-data/4KB",          // 500,000 files, 3.5 GB
        flat_10mb    => "../../test-data/10MB",         // 1,000 files, 9.8 GB
        flat_1gb     => "../../test-data/1GB",          // 16 files, 16 GB
        flat_10gb    => "../../test-data/10GB",         // 16 files, 160 GB
        // test-data/Mixed subfolders (each one a single file size)
        mixed_1kb    => "../../test-data/Mixed/1KB",    // 1,000,000 files, 3.8 GB
        mixed_2kb    => "../../test-data/Mixed/2KB",    // 15,000 files, 59 MB
        mixed_3kb    => "../../test-data/Mixed/3KB",    // 15 files
        mixed_4kb    => "../../test-data/Mixed/4KB",    // 1,500,000 files, 11 GB
        mixed_5kb    => "../../test-data/Mixed/5KB",    // 15 files
        mixed_6kb    => "../../test-data/Mixed/6KB",    // 15 files
        mixed_7kb    => "../../test-data/Mixed/7KB",    // 15 files
        mixed_8kb    => "../../test-data/Mixed/8KB",    // 15 files
        mixed_9kb    => "../../test-data/Mixed/9KB",    // 15 files
        mixed_10kb   => "../../test-data/Mixed/10KB",   // 15 files
        mixed_11kb   => "../../test-data/Mixed/11KB",   // 15 files
        mixed_12kb   => "../../test-data/Mixed/12KB",   // 15 files
        mixed_13kb   => "../../test-data/Mixed/13KB",   // 15 files
        mixed_32kb   => "../../test-data/Mixed/32KB",   // 15 files
        mixed_512kb  => "../../test-data/Mixed/512KB",  // 12,345 files, 6.1 GB
        mixed_8mb    => "../../test-data/Mixed/8MB",    // 5,000 files, 39 GB
        mixed_24mb   => "../../test-data/Mixed/24MB",   // 5,000 files, 117 GB
        mixed_32mb   => "../../test-data/Mixed/32MB",   // 500 files, 16 GB
        mixed_64mb   => "../../test-data/Mixed/64MB",   // 100 files, 6.3 GB
        // The whole Mixed tree in one run (all sizes, nested directories)
        mixed_all    => "../../test-data/Mixed",        // ~2,538,000 files, 199 GB
        // Mixed/15GB is left out: it's empty.
    },
}

#[test]
fn csv_field_escapes_special_characters() {
    assert_eq!(csv_field("2KB x 15k"), "2KB x 15k");
    assert_eq!(csv_field("a,b"), "\"a,b\"");
    assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_field("line\nbreak"), "\"line\nbreak\"");
}
