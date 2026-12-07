//! Benchmark matrix: case (read size, threads, channel size, upload clients) x scenario (a test-data collection).
//!
//! Every test is named `tests::<case>::<scenario>`, e.g. `tests::r4_t128_c1024_u128::t1gb_64mb`. These tests
//! are `#[ignore]`d, so always pass `--ignored`. Use `--test-threads=1` so they run one at a time
//! in a fixed order. Filters are substring matches; you can give several, plus any number of `--skip`.
//!
//!   cargo test --release -- --ignored --test-threads=1                   # everything
//!   cargo test --release -- --ignored --test-threads=1 r4_t128_c1024_u128           # one case, every scenario
//!   cargo test --release -- --ignored --test-threads=1 r4_ r8_   # several cases
//!   cargo test --release -- --ignored --test-threads=1 t1gb_             # everything in test-data/1GB
//!   cargo test --release -- --ignored --test-threads=1 _all              # each whole parent folder
//!   cargo test --release -- --ignored --test-threads=1 _64mb             # 64MB files, every folder
//!   cargo test --release -- --ignored --test-threads=1 t1gb_64mb         # one scenario, every case
//!   cargo test --release -- --ignored --test-threads=1 r4_t128_c1024_u128::t1gb_64mb
//!   cargo test --release -- --ignored --test-threads=1 --skip _t32_ --skip t5gb_
//!   cargo test --release -- --ignored --list t1gb_                       # see what a filter selects
//!   BENCH_ITERATIONS=3 cargo test --release -- --ignored --test-threads=1 r4_t128_c1024_u128::t1gb_64mb
//!
//! Cases and scenarios are both defined in the `bench_matrix!` call at the bottom of this file.
//!
//! Each run appends a row to `data/bench_results.csv` (status=error rows too). If the file's header
//! doesn't match the current schema, the old file is renamed aside rather than mixed with new rows.
//!
//! Page cache: iteration 1 of a cell may hit a cold-ish cache, and later iterations (and later
//! cases reading the same scenario) are likely warm. All current datasets (20 GB max) fit in
//! RAM (48 GB), so later runs will mostly read from cache. Compare medians per cell, and don't treat iteration 1 as a verified
//! cold-cache run.

use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{config::Config, file_reader, scanner};

const RESULTS_FILE: &str = "data/bench_results.csv";
const CSV_HEADER: &str = "timestamp,case,read_size_mb,threads,channel_limit,upload_clients,scenario,iteration,status,files,total_bytes,\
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

/// One benchmark configuration (the tunables from `Config`).
#[derive(Clone, Copy)]
pub struct Case {
    pub name: &'static str,
    pub read_size_mb: u64,
    pub threads: usize,
    pub channel_limit: usize,
    pub upload_clients: usize,
}

fn run_bench(case: Case, scenario: Scenario) {
    // Recover from poisoning so one failed benchmark doesn't fail all the later ones.
    let _guard = BENCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let config = Arc::new(Config {
        data_read_size_mb: case.read_size_mb,
        reader_threads: case.threads,
        bounded_channel_limit: case.channel_limit,
        number_of_upload_clients: case.upload_clients,
        directory: scenario.directory,
        ..Config::new()
    });

    // One runtime per cell, built the same way as #[tokio::main]; its startup isn't timed.
    let runtime = tokio::runtime::Runtime::new().expect("failed to build tokio runtime");

    let mut failures = Vec::new();
    for iteration in 1..=iterations() {
        let (result, error) = runtime.block_on(run_once(Arc::clone(&config)));
        record(case, scenario, iteration, &result, error.as_deref());
        if let Some(e) = error {
            failures.push(format!("iteration {iteration}: {e}"));
        }
    }

    assert!(failures.is_empty(), "{} / {} failed: {failures:?}", case.name, scenario.name);
}

/// Runs scan + read/upload once. On failure, returns whatever was measured before the error.
async fn run_once(config: Arc<Config>) -> (BenchResult, Option<String>) {
    let mut result = BenchResult::default();

    let start = Instant::now();
    let files = match scanner::get_files_list(Arc::clone(&config), Default::default()).await {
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
    let outcome = file_reader::read_and_upload(files, Arc::clone(&config), Default::default(), Default::default()).await;
    result.read_upload = start.elapsed();

    let error = outcome.err().map(|e| format!("read/upload failed: {e}"));
    (result, error)
}

fn record(
    case: Case,
    scenario: Scenario,
    iteration: usize,
    r: &BenchResult,
    error: Option<&str>,
) {
    let status = if error.is_some() { "error" } else { "ok" };
    let Case { name, read_size_mb, threads, channel_limit, upload_clients } = case;

    eprintln!(
        "[BENCH] {name} #{iteration} | read={read_size_mb}MB threads={threads} channel={channel_limit} uploads={upload_clients} | {} | {status} | \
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
        "{timestamp},{name},{read_size_mb},{threads},{channel_limit},{upload_clients},{},{iteration},{status},{},{},{:.3},{:.3},{:.3},{:.2},{:.2},{}",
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
        cases: { $($case:ident => ($read:expr, $threads:expr, $channel:expr, $uploads:expr)),* $(,)? },
        scenarios: $scenarios:tt $(,)?
    ) => {
        $( bench_case!($case, $read, $threads, $channel, $uploads, $scenarios); )*
    };
}

macro_rules! bench_case {
    ($case:ident, $read:expr, $threads:expr, $channel:expr, $uploads:expr, { $($scenario:ident => $dir:expr),* $(,)? }) => {
        mod $case {
            use super::*;
            $(
                #[test]
                #[ignore = "benchmark"]
                fn $scenario() {
                    let scenario = Scenario { name: stringify!($scenario), directory: $dir };
                    let case = Case {
                        name: stringify!($case),
                        read_size_mb: $read,
                        threads: $threads,
                        channel_limit: $channel,
                        upload_clients: $uploads,
                    };
                    run_bench(case, scenario);
                }
            )*
        }
    };
}

bench_matrix! {
    // case => (read size MB, reader threads, channel limit, upload clients)
    // Name = r<read MB>_t<threads>_c<channel>_u<uploads>. Full grid (256 cases):
    // read [1, 4, 16, 32] x threads [16, 64, 128, 256] x channel [64, 256, 1024, 4096] x uploads [64, 128, 256, 512].
    cases: {
        r1_t16_c64_u64 => (1, 16, 64, 64),
        r1_t16_c64_u128 => (1, 16, 64, 128),
        r1_t16_c64_u256 => (1, 16, 64, 256),
        r1_t16_c64_u512 => (1, 16, 64, 512),
        r1_t16_c256_u64 => (1, 16, 256, 64),
        r1_t16_c256_u128 => (1, 16, 256, 128),
        r1_t16_c256_u256 => (1, 16, 256, 256),
        r1_t16_c256_u512 => (1, 16, 256, 512),
        r1_t16_c1024_u64 => (1, 16, 1024, 64),
        r1_t16_c1024_u128 => (1, 16, 1024, 128),
        r1_t16_c1024_u256 => (1, 16, 1024, 256),
        r1_t16_c1024_u512 => (1, 16, 1024, 512),
        r1_t16_c4096_u64 => (1, 16, 4096, 64),
        r1_t16_c4096_u128 => (1, 16, 4096, 128),
        r1_t16_c4096_u256 => (1, 16, 4096, 256),
        r1_t16_c4096_u512 => (1, 16, 4096, 512),
        r1_t64_c64_u64 => (1, 64, 64, 64),
        r1_t64_c64_u128 => (1, 64, 64, 128),
        r1_t64_c64_u256 => (1, 64, 64, 256),
        r1_t64_c64_u512 => (1, 64, 64, 512),
        r1_t64_c256_u64 => (1, 64, 256, 64),
        r1_t64_c256_u128 => (1, 64, 256, 128),
        r1_t64_c256_u256 => (1, 64, 256, 256),
        r1_t64_c256_u512 => (1, 64, 256, 512),
        r1_t64_c1024_u64 => (1, 64, 1024, 64),
        r1_t64_c1024_u128 => (1, 64, 1024, 128),
        r1_t64_c1024_u256 => (1, 64, 1024, 256),
        r1_t64_c1024_u512 => (1, 64, 1024, 512),
        r1_t64_c4096_u64 => (1, 64, 4096, 64),
        r1_t64_c4096_u128 => (1, 64, 4096, 128),
        r1_t64_c4096_u256 => (1, 64, 4096, 256),
        r1_t64_c4096_u512 => (1, 64, 4096, 512),
        r1_t128_c64_u64 => (1, 128, 64, 64),
        r1_t128_c64_u128 => (1, 128, 64, 128),
        r1_t128_c64_u256 => (1, 128, 64, 256),
        r1_t128_c64_u512 => (1, 128, 64, 512),
        r1_t128_c256_u64 => (1, 128, 256, 64),
        r1_t128_c256_u128 => (1, 128, 256, 128),
        r1_t128_c256_u256 => (1, 128, 256, 256),
        r1_t128_c256_u512 => (1, 128, 256, 512),
        r1_t128_c1024_u64 => (1, 128, 1024, 64),
        r1_t128_c1024_u128 => (1, 128, 1024, 128),
        r1_t128_c1024_u256 => (1, 128, 1024, 256),
        r1_t128_c1024_u512 => (1, 128, 1024, 512),
        r1_t128_c4096_u64 => (1, 128, 4096, 64),
        r1_t128_c4096_u128 => (1, 128, 4096, 128),
        r1_t128_c4096_u256 => (1, 128, 4096, 256),
        r1_t128_c4096_u512 => (1, 128, 4096, 512),
        r1_t256_c64_u64 => (1, 256, 64, 64),
        r1_t256_c64_u128 => (1, 256, 64, 128),
        r1_t256_c64_u256 => (1, 256, 64, 256),
        r1_t256_c64_u512 => (1, 256, 64, 512),
        r1_t256_c256_u64 => (1, 256, 256, 64),
        r1_t256_c256_u128 => (1, 256, 256, 128),
        r1_t256_c256_u256 => (1, 256, 256, 256),
        r1_t256_c256_u512 => (1, 256, 256, 512),
        r1_t256_c1024_u64 => (1, 256, 1024, 64),
        r1_t256_c1024_u128 => (1, 256, 1024, 128),
        r1_t256_c1024_u256 => (1, 256, 1024, 256),
        r1_t256_c1024_u512 => (1, 256, 1024, 512),
        r1_t256_c4096_u64 => (1, 256, 4096, 64),
        r1_t256_c4096_u128 => (1, 256, 4096, 128),
        r1_t256_c4096_u256 => (1, 256, 4096, 256),
        r1_t256_c4096_u512 => (1, 256, 4096, 512),
        r4_t16_c64_u64 => (4, 16, 64, 64),
        r4_t16_c64_u128 => (4, 16, 64, 128),
        r4_t16_c64_u256 => (4, 16, 64, 256),
        r4_t16_c64_u512 => (4, 16, 64, 512),
        r4_t16_c256_u64 => (4, 16, 256, 64),
        r4_t16_c256_u128 => (4, 16, 256, 128),
        r4_t16_c256_u256 => (4, 16, 256, 256),
        r4_t16_c256_u512 => (4, 16, 256, 512),
        r4_t16_c1024_u64 => (4, 16, 1024, 64),
        r4_t16_c1024_u128 => (4, 16, 1024, 128),
        r4_t16_c1024_u256 => (4, 16, 1024, 256),
        r4_t16_c1024_u512 => (4, 16, 1024, 512),
        r4_t16_c4096_u64 => (4, 16, 4096, 64),
        r4_t16_c4096_u128 => (4, 16, 4096, 128),
        r4_t16_c4096_u256 => (4, 16, 4096, 256),
        r4_t16_c4096_u512 => (4, 16, 4096, 512),
        r4_t64_c64_u64 => (4, 64, 64, 64),
        r4_t64_c64_u128 => (4, 64, 64, 128),
        r4_t64_c64_u256 => (4, 64, 64, 256),
        r4_t64_c64_u512 => (4, 64, 64, 512),
        r4_t64_c256_u64 => (4, 64, 256, 64),
        r4_t64_c256_u128 => (4, 64, 256, 128),
        r4_t64_c256_u256 => (4, 64, 256, 256),
        r4_t64_c256_u512 => (4, 64, 256, 512),
        r4_t64_c1024_u64 => (4, 64, 1024, 64),
        r4_t64_c1024_u128 => (4, 64, 1024, 128),
        r4_t64_c1024_u256 => (4, 64, 1024, 256),
        r4_t64_c1024_u512 => (4, 64, 1024, 512),
        r4_t64_c4096_u64 => (4, 64, 4096, 64),
        r4_t64_c4096_u128 => (4, 64, 4096, 128),
        r4_t64_c4096_u256 => (4, 64, 4096, 256),
        r4_t64_c4096_u512 => (4, 64, 4096, 512),
        r4_t128_c64_u64 => (4, 128, 64, 64),
        r4_t128_c64_u128 => (4, 128, 64, 128),
        r4_t128_c64_u256 => (4, 128, 64, 256),
        r4_t128_c64_u512 => (4, 128, 64, 512),
        r4_t128_c256_u64 => (4, 128, 256, 64),
        r4_t128_c256_u128 => (4, 128, 256, 128),
        r4_t128_c256_u256 => (4, 128, 256, 256),
        r4_t128_c256_u512 => (4, 128, 256, 512),
        r4_t128_c1024_u64 => (4, 128, 1024, 64),
        r4_t128_c1024_u128 => (4, 128, 1024, 128),
        r4_t128_c1024_u256 => (4, 128, 1024, 256),
        r4_t128_c1024_u512 => (4, 128, 1024, 512),
        r4_t128_c4096_u64 => (4, 128, 4096, 64),
        r4_t128_c4096_u128 => (4, 128, 4096, 128),
        r4_t128_c4096_u256 => (4, 128, 4096, 256),
        r4_t128_c4096_u512 => (4, 128, 4096, 512),
        r4_t256_c64_u64 => (4, 256, 64, 64),
        r4_t256_c64_u128 => (4, 256, 64, 128),
        r4_t256_c64_u256 => (4, 256, 64, 256),
        r4_t256_c64_u512 => (4, 256, 64, 512),
        r4_t256_c256_u64 => (4, 256, 256, 64),
        r4_t256_c256_u128 => (4, 256, 256, 128),
        r4_t256_c256_u256 => (4, 256, 256, 256),
        r4_t256_c256_u512 => (4, 256, 256, 512),
        r4_t256_c1024_u64 => (4, 256, 1024, 64),
        r4_t256_c1024_u128 => (4, 256, 1024, 128),
        r4_t256_c1024_u256 => (4, 256, 1024, 256),
        r4_t256_c1024_u512 => (4, 256, 1024, 512),
        r4_t256_c4096_u64 => (4, 256, 4096, 64),
        r4_t256_c4096_u128 => (4, 256, 4096, 128),
        r4_t256_c4096_u256 => (4, 256, 4096, 256),
        r4_t256_c4096_u512 => (4, 256, 4096, 512),
        r16_t16_c64_u64 => (16, 16, 64, 64),
        r16_t16_c64_u128 => (16, 16, 64, 128),
        r16_t16_c64_u256 => (16, 16, 64, 256),
        r16_t16_c64_u512 => (16, 16, 64, 512),
        r16_t16_c256_u64 => (16, 16, 256, 64),
        r16_t16_c256_u128 => (16, 16, 256, 128),
        r16_t16_c256_u256 => (16, 16, 256, 256),
        r16_t16_c256_u512 => (16, 16, 256, 512),
        r16_t16_c1024_u64 => (16, 16, 1024, 64),
        r16_t16_c1024_u128 => (16, 16, 1024, 128),
        r16_t16_c1024_u256 => (16, 16, 1024, 256),
        r16_t16_c1024_u512 => (16, 16, 1024, 512),
        r16_t16_c4096_u64 => (16, 16, 4096, 64),
        r16_t16_c4096_u128 => (16, 16, 4096, 128),
        r16_t16_c4096_u256 => (16, 16, 4096, 256),
        r16_t16_c4096_u512 => (16, 16, 4096, 512),
        r16_t64_c64_u64 => (16, 64, 64, 64),
        r16_t64_c64_u128 => (16, 64, 64, 128),
        r16_t64_c64_u256 => (16, 64, 64, 256),
        r16_t64_c64_u512 => (16, 64, 64, 512),
        r16_t64_c256_u64 => (16, 64, 256, 64),
        r16_t64_c256_u128 => (16, 64, 256, 128),
        r16_t64_c256_u256 => (16, 64, 256, 256),
        r16_t64_c256_u512 => (16, 64, 256, 512),
        r16_t64_c1024_u64 => (16, 64, 1024, 64),
        r16_t64_c1024_u128 => (16, 64, 1024, 128),
        r16_t64_c1024_u256 => (16, 64, 1024, 256),
        r16_t64_c1024_u512 => (16, 64, 1024, 512),
        r16_t64_c4096_u64 => (16, 64, 4096, 64),
        r16_t64_c4096_u128 => (16, 64, 4096, 128),
        r16_t64_c4096_u256 => (16, 64, 4096, 256),
        r16_t64_c4096_u512 => (16, 64, 4096, 512),
        r16_t128_c64_u64 => (16, 128, 64, 64),
        r16_t128_c64_u128 => (16, 128, 64, 128),
        r16_t128_c64_u256 => (16, 128, 64, 256),
        r16_t128_c64_u512 => (16, 128, 64, 512),
        r16_t128_c256_u64 => (16, 128, 256, 64),
        r16_t128_c256_u128 => (16, 128, 256, 128),
        r16_t128_c256_u256 => (16, 128, 256, 256),
        r16_t128_c256_u512 => (16, 128, 256, 512),
        r16_t128_c1024_u64 => (16, 128, 1024, 64),
        r16_t128_c1024_u128 => (16, 128, 1024, 128),
        r16_t128_c1024_u256 => (16, 128, 1024, 256),
        r16_t128_c1024_u512 => (16, 128, 1024, 512),
        r16_t128_c4096_u64 => (16, 128, 4096, 64),
        r16_t128_c4096_u128 => (16, 128, 4096, 128),
        r16_t128_c4096_u256 => (16, 128, 4096, 256),
        r16_t128_c4096_u512 => (16, 128, 4096, 512),
        r16_t256_c64_u64 => (16, 256, 64, 64),
        r16_t256_c64_u128 => (16, 256, 64, 128),
        r16_t256_c64_u256 => (16, 256, 64, 256),
        r16_t256_c64_u512 => (16, 256, 64, 512),
        r16_t256_c256_u64 => (16, 256, 256, 64),
        r16_t256_c256_u128 => (16, 256, 256, 128),
        r16_t256_c256_u256 => (16, 256, 256, 256),
        r16_t256_c256_u512 => (16, 256, 256, 512),
        r16_t256_c1024_u64 => (16, 256, 1024, 64),
        r16_t256_c1024_u128 => (16, 256, 1024, 128),
        r16_t256_c1024_u256 => (16, 256, 1024, 256),
        r16_t256_c1024_u512 => (16, 256, 1024, 512),
        r16_t256_c4096_u64 => (16, 256, 4096, 64),
        r16_t256_c4096_u128 => (16, 256, 4096, 128),
        r16_t256_c4096_u256 => (16, 256, 4096, 256),
        r16_t256_c4096_u512 => (16, 256, 4096, 512),
        r32_t16_c64_u64 => (32, 16, 64, 64),
        r32_t16_c64_u128 => (32, 16, 64, 128),
        r32_t16_c64_u256 => (32, 16, 64, 256),
        r32_t16_c64_u512 => (32, 16, 64, 512),
        r32_t16_c256_u64 => (32, 16, 256, 64),
        r32_t16_c256_u128 => (32, 16, 256, 128),
        r32_t16_c256_u256 => (32, 16, 256, 256),
        r32_t16_c256_u512 => (32, 16, 256, 512),
        r32_t16_c1024_u64 => (32, 16, 1024, 64),
        r32_t16_c1024_u128 => (32, 16, 1024, 128),
        r32_t16_c1024_u256 => (32, 16, 1024, 256),
        r32_t16_c1024_u512 => (32, 16, 1024, 512),
        r32_t16_c4096_u64 => (32, 16, 4096, 64),
        r32_t16_c4096_u128 => (32, 16, 4096, 128),
        r32_t16_c4096_u256 => (32, 16, 4096, 256),
        r32_t16_c4096_u512 => (32, 16, 4096, 512),
        r32_t64_c64_u64 => (32, 64, 64, 64),
        r32_t64_c64_u128 => (32, 64, 64, 128),
        r32_t64_c64_u256 => (32, 64, 64, 256),
        r32_t64_c64_u512 => (32, 64, 64, 512),
        r32_t64_c256_u64 => (32, 64, 256, 64),
        r32_t64_c256_u128 => (32, 64, 256, 128),
        r32_t64_c256_u256 => (32, 64, 256, 256),
        r32_t64_c256_u512 => (32, 64, 256, 512),
        r32_t64_c1024_u64 => (32, 64, 1024, 64),
        r32_t64_c1024_u128 => (32, 64, 1024, 128),
        r32_t64_c1024_u256 => (32, 64, 1024, 256),
        r32_t64_c1024_u512 => (32, 64, 1024, 512),
        r32_t64_c4096_u64 => (32, 64, 4096, 64),
        r32_t64_c4096_u128 => (32, 64, 4096, 128),
        r32_t64_c4096_u256 => (32, 64, 4096, 256),
        r32_t64_c4096_u512 => (32, 64, 4096, 512),
        r32_t128_c64_u64 => (32, 128, 64, 64),
        r32_t128_c64_u128 => (32, 128, 64, 128),
        r32_t128_c64_u256 => (32, 128, 64, 256),
        r32_t128_c64_u512 => (32, 128, 64, 512),
        r32_t128_c256_u64 => (32, 128, 256, 64),
        r32_t128_c256_u128 => (32, 128, 256, 128),
        r32_t128_c256_u256 => (32, 128, 256, 256),
        r32_t128_c256_u512 => (32, 128, 256, 512),
        r32_t128_c1024_u64 => (32, 128, 1024, 64),
        r32_t128_c1024_u128 => (32, 128, 1024, 128),
        r32_t128_c1024_u256 => (32, 128, 1024, 256),
        r32_t128_c1024_u512 => (32, 128, 1024, 512),
        r32_t128_c4096_u64 => (32, 128, 4096, 64),
        r32_t128_c4096_u128 => (32, 128, 4096, 128),
        r32_t128_c4096_u256 => (32, 128, 4096, 256),
        r32_t128_c4096_u512 => (32, 128, 4096, 512),
        r32_t256_c64_u64 => (32, 256, 64, 64),
        r32_t256_c64_u128 => (32, 256, 64, 128),
        r32_t256_c64_u256 => (32, 256, 64, 256),
        r32_t256_c64_u512 => (32, 256, 64, 512),
        r32_t256_c256_u64 => (32, 256, 256, 64),
        r32_t256_c256_u128 => (32, 256, 256, 128),
        r32_t256_c256_u256 => (32, 256, 256, 256),
        r32_t256_c256_u512 => (32, 256, 256, 512),
        r32_t256_c1024_u64 => (32, 256, 1024, 64),
        r32_t256_c1024_u128 => (32, 256, 1024, 128),
        r32_t256_c1024_u256 => (32, 256, 1024, 256),
        r32_t256_c1024_u512 => (32, 256, 1024, 512),
        r32_t256_c4096_u64 => (32, 256, 4096, 64),
        r32_t256_c4096_u128 => (32, 256, 4096, 128),
        r32_t256_c4096_u256 => (32, 256, 4096, 256),
        r32_t256_c4096_u512 => (32, 256, 4096, 512),
    },
    // Paths are relative to the crate root (where cargo runs tests).
    // Naming: t<folder total>_<file size>, plus t<folder total>_all for the whole parent folder.
    // So `t1gb_` selects everything under test-data/1GB, and `_64mb` selects 64MB files in every
    // folder. No name may be a substring of another, so an exact name selects exactly one scenario.
    scenarios: {
        // test-data/100MB
        t100mb_50b   => "../../test-data/100MB/50B",    // 2097152 files
        t100mb_512b   => "../../test-data/100MB/512B",  // 204800 files
        t100mb_4kb   => "../../test-data/100MB/4KB",    // 25601 files
        t100mb_16kb   => "../../test-data/100MB/16KB",  // 6401 files
        t100mb_1mb   => "../../test-data/100MB/1MB",    // 100 files
        t100mb_2mb   => "../../test-data/100MB/2MB",    // 50 files
        t100mb_8mb   => "../../test-data/100MB/8MB",    // 13 files
        t100mb_32mb  => "../../test-data/100MB/32MB",   // 4 files
        t100mb_all   => "../../test-data/100MB",        // 32169 files, ~600 MB
        // test-data/512MB
        t512mb_1kb   => "../../test-data/512MB/1KB",    // 524288 files
        t512mb_4kb   => "../../test-data/512MB/4KB",    // 131072 files
        t512mb_16kb  => "../../test-data/512MB/16KB",    // 32768 files
        t512mb_64kb  => "../../test-data/512MB/64KB",    // 8192 files
        t512mb_256kb => "../../test-data/512MB/256KB",    // 2048 files
        t512mb_1mb   => "../../test-data/512MB/1MB",    // 512 files
        t512mb_8mb   => "../../test-data/512MB/8MB",    // 64 files
        t512mb_32mb  => "../../test-data/512MB/32MB",   // 16 files
        t512mb_64mb  => "../../test-data/512MB/64MB",   // 8 files
        t512mb_all   => "../../test-data/512MB",        // 65k files, 2 GB
        // test-data/1GB
        t1gb_32mb    => "../../test-data/1GB/32MB",     // 32 files
        t1gb_64mb    => "../../test-data/1GB/64MB",     // 16 files
        t1gb_128mb   => "../../test-data/1GB/128MB",    // 8 files
        t1gb_256mb   => "../../test-data/1GB/256MB",    // 4 files
        t1gb_all     => "../../test-data/1GB",          // 60 files, 4 GB
        // test-data/5GB
        t5gb_128mb   => "../../test-data/5GB/128MB",    // 40 files
        t5gb_256mb   => "../../test-data/5GB/256MB",    // 20 files
        t5gb_512mb   => "../../test-data/5GB/512MB",    // 10 files
        t5gb_1gb     => "../../test-data/5GB/1GB",      // 5 files
        t5gb_all     => "../../test-data/5GB",          // 75 files, 20 GB
        // test-data/10GB is left out: it's empty.
    },
}

#[test]
fn csv_field_escapes_special_characters() {
    assert_eq!(csv_field("2KB x 15k"), "2KB x 15k");
    assert_eq!(csv_field("a,b"), "\"a,b\"");
    assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_field("line\nbreak"), "\"line\nbreak\"");
}
