//! Benchmarks: every case (a set of tunables) runs against every scenario (a test-data folder).
//!
//! Each test is named `tests::<case>::<scenario>`, e.g. `tests::r4_t128_c64_u32::t1gb_64mb`.
//! They are `#[ignore]`d, so pass `--ignored`, and `--test-threads=1` so they run one at a time.
//! Filters match any part of the name.
//!
//!   cargo test --release -- --ignored --test-threads=1 r4_t128_c64_u32::t1gb_64mb   # one test
//!   cargo test --release -- --ignored --test-threads=1 r4_t128_c64_u32              # one case, every scenario
//!   cargo test --release -- --ignored --test-threads=1 t1gb_64mb                    # one scenario, every case
//!   cargo test --release -- --ignored --list t1gb_                                  # see what a filter selects
//!   BENCH_ITERATIONS=3 cargo test --release -- --ignored --test-threads=1 ...       # repeat each test
//!
//! Each run adds a row to `data/bench_results.csv`. See README.md for the full guide.

use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{config::Config, file_reader, scanner};

// ============================================================================
// Cases
// ============================================================================

/// The tunables of one benchmark. Field names match `Config`.
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    data_read_size_mb: u64,
    reader_threads: usize,
    reader_channel_limit: usize,
    uploader_threads: usize,
    scanner_threads: usize,
    scanner_channel_limit: usize,
    max_memory_used_mb: usize,
    bandwidth_limit_mbps: u32,
}

/// Every case starts from these settings and lists only the ones it changes.
const BASE: Case = Case {
    name: "",
    data_read_size_mb: 4,
    reader_threads: 128,
    reader_channel_limit: 64,
    uploader_threads: 32,
    scanner_threads: 512,
    scanner_channel_limit: 1,
    max_memory_used_mb: 512, // same for every case
    bandwidth_limit_mbps: 40, // same for every case
};

/// A test-data folder to benchmark against.
#[derive(Clone, Copy)]
struct Scenario {
    name: &'static str,
    directory: &'static str,
}

/// Creates one test for every case x scenario pair: `mod <case> { fn <scenario>() }`.
macro_rules! benchmarks {
    (
        cases: { $( $case:ident { $($field:ident: $value:expr),* $(,)? } ),* $(,)? },
        scenarios: $scenarios:tt $(,)?
    ) => {
        $( benchmark_case!($case { $($field: $value),* } $scenarios); )*
    };
}

macro_rules! benchmark_case {
    ($case:ident { $($field:ident: $value:expr),* } { $($scenario:ident => $directory:expr),* $(,)? }) => {
        mod $case {
            use super::*;

            fn case() -> Case {
                Case { name: stringify!($case), $($field: $value,)* ..BASE }
            }

            $(
                #[test]
                #[ignore = "benchmark"]
                fn $scenario() {
                    run_benchmark(case(), Scenario { name: stringify!($scenario), directory: $directory });
                }
            )*
        }
    };
}

benchmarks! {
    cases: {
        // --- Reader / uploader grid (54 cases) -----------------------------------------
        // Name: r<read MB>_t<reader threads>_c<reader channel>_u<upload threads>
        // read [1, 4, 16] x reader threads [32, 128, 512] x channel [64, 1024] x uploads [8, 32, 128]

        r1_t32_c64_u8       { data_read_size_mb: 1,  reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 8 },
        r1_t32_c64_u32      { data_read_size_mb: 1,  reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 32 },
        r1_t32_c64_u128     { data_read_size_mb: 1,  reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 128 },
        r1_t32_c1024_u8     { data_read_size_mb: 1,  reader_threads: 32,  reader_channel_limit: 1024, uploader_threads: 8 },
        r1_t32_c1024_u32    { data_read_size_mb: 1,  reader_threads: 32,  reader_channel_limit: 1024, uploader_threads: 32 },
        r1_t32_c1024_u128   { data_read_size_mb: 1,  reader_threads: 32,  reader_channel_limit: 1024, uploader_threads: 128 },
        r1_t128_c64_u8      { data_read_size_mb: 1,  reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 8 },
        r1_t128_c64_u32     { data_read_size_mb: 1,  reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 32 },
        r1_t128_c64_u128    { data_read_size_mb: 1,  reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 128 },
        r1_t128_c1024_u8    { data_read_size_mb: 1,  reader_threads: 128, reader_channel_limit: 1024, uploader_threads: 8 },
        r1_t128_c1024_u32   { data_read_size_mb: 1,  reader_threads: 128, reader_channel_limit: 1024, uploader_threads: 32 },
        r1_t128_c1024_u128  { data_read_size_mb: 1,  reader_threads: 128, reader_channel_limit: 1024, uploader_threads: 128 },
        r1_t512_c64_u8      { data_read_size_mb: 1,  reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 8 },
        r1_t512_c64_u32     { data_read_size_mb: 1,  reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 32 },
        r1_t512_c64_u128    { data_read_size_mb: 1,  reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 128 },
        r1_t512_c1024_u8    { data_read_size_mb: 1,  reader_threads: 512, reader_channel_limit: 1024, uploader_threads: 8 },
        r1_t512_c1024_u32   { data_read_size_mb: 1,  reader_threads: 512, reader_channel_limit: 1024, uploader_threads: 32 },
        r1_t512_c1024_u128  { data_read_size_mb: 1,  reader_threads: 512, reader_channel_limit: 1024, uploader_threads: 128 },

        r4_t32_c64_u8       { data_read_size_mb: 4,  reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 8 },
        r4_t32_c64_u32      { data_read_size_mb: 4,  reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 32 },
        r4_t32_c64_u128     { data_read_size_mb: 4,  reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 128 },
        r4_t32_c1024_u8     { data_read_size_mb: 4,  reader_threads: 32,  reader_channel_limit: 1024, uploader_threads: 8 },
        r4_t32_c1024_u32    { data_read_size_mb: 4,  reader_threads: 32,  reader_channel_limit: 1024, uploader_threads: 32 },
        r4_t32_c1024_u128   { data_read_size_mb: 4,  reader_threads: 32,  reader_channel_limit: 1024, uploader_threads: 128 },
        r4_t128_c64_u8      { data_read_size_mb: 4,  reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 8 },
        r4_t128_c64_u32     { data_read_size_mb: 4,  reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 32 },
        r4_t128_c64_u128    { data_read_size_mb: 4,  reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 128 },
        r4_t128_c1024_u8    { data_read_size_mb: 4,  reader_threads: 128, reader_channel_limit: 1024, uploader_threads: 8 },
        r4_t128_c1024_u32   { data_read_size_mb: 4,  reader_threads: 128, reader_channel_limit: 1024, uploader_threads: 32 },
        r4_t128_c1024_u128  { data_read_size_mb: 4,  reader_threads: 128, reader_channel_limit: 1024, uploader_threads: 128 },
        r4_t512_c64_u8      { data_read_size_mb: 4,  reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 8 },
        r4_t512_c64_u32     { data_read_size_mb: 4,  reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 32 },
        r4_t512_c64_u128    { data_read_size_mb: 4,  reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 128 },
        r4_t512_c1024_u8    { data_read_size_mb: 4,  reader_threads: 512, reader_channel_limit: 1024, uploader_threads: 8 },
        r4_t512_c1024_u32   { data_read_size_mb: 4,  reader_threads: 512, reader_channel_limit: 1024, uploader_threads: 32 },
        r4_t512_c1024_u128  { data_read_size_mb: 4,  reader_threads: 512, reader_channel_limit: 1024, uploader_threads: 128 },

        r16_t32_c64_u8      { data_read_size_mb: 16, reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 8 },
        r16_t32_c64_u32     { data_read_size_mb: 16, reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 32 },
        r16_t32_c64_u128    { data_read_size_mb: 16, reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 128 },
        r16_t32_c1024_u8    { data_read_size_mb: 16, reader_threads: 32,  reader_channel_limit: 1024, uploader_threads: 8 },
        r16_t32_c1024_u32   { data_read_size_mb: 16, reader_threads: 32,  reader_channel_limit: 1024, uploader_threads: 32 },
        r16_t32_c1024_u128  { data_read_size_mb: 16, reader_threads: 32,  reader_channel_limit: 1024, uploader_threads: 128 },
        r16_t128_c64_u8     { data_read_size_mb: 16, reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 8 },
        r16_t128_c64_u32    { data_read_size_mb: 16, reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 32 },
        r16_t128_c64_u128   { data_read_size_mb: 16, reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 128 },
        r16_t128_c1024_u8   { data_read_size_mb: 16, reader_threads: 128, reader_channel_limit: 1024, uploader_threads: 8 },
        r16_t128_c1024_u32  { data_read_size_mb: 16, reader_threads: 128, reader_channel_limit: 1024, uploader_threads: 32 },
        r16_t128_c1024_u128 { data_read_size_mb: 16, reader_threads: 128, reader_channel_limit: 1024, uploader_threads: 128 },
        r16_t512_c64_u8     { data_read_size_mb: 16, reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 8 },
        r16_t512_c64_u32    { data_read_size_mb: 16, reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 32 },
        r16_t512_c64_u128   { data_read_size_mb: 16, reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 128 },
        r16_t512_c1024_u8   { data_read_size_mb: 16, reader_threads: 512, reader_channel_limit: 1024, uploader_threads: 8 },
        r16_t512_c1024_u32  { data_read_size_mb: 16, reader_threads: 512, reader_channel_limit: 1024, uploader_threads: 32 },
        r16_t512_c1024_u128 { data_read_size_mb: 16, reader_threads: 512, reader_channel_limit: 1024, uploader_threads: 128 },

        // --- Scanner (6 cases) ------------------------------------------------------------
        // Start from BASE (same as r4_t128_c64_u32, scanner threads 512, channel 1) and change one setting.
        // Compare them with r4_t128_c64_u32. The `_dirs` scenarios show the scanner best.

        st8    { scanner_threads: 8 },
        st32   { scanner_threads: 32 },
        st128  { scanner_threads: 128 },

        sc8    { scanner_channel_limit: 8 },
        sc64   { scanner_channel_limit: 64 },
        sc256  { scanner_channel_limit: 256 },
    },

    // Name: t<parent folder>_<file size>, plus t<parent folder>_all for the whole parent folder.
    // No name is part of another, so an exact name selects one scenario.
    // Paths are relative to the repo root (where cargo runs tests).
    scenarios: {
        // test-data/100MB
        t100mb_1mb   => "../../test-data/100MB/1MB",    // 100 files
        t100mb_2mb   => "../../test-data/100MB/2MB",    // 50 files
        t100mb_8mb   => "../../test-data/100MB/8MB",    // 13 files
        t100mb_32mb  => "../../test-data/100MB/32MB",   // 4 files
        t100mb_dirs  => "../../test-data/100MB/Dirs",   // 100,000 empty directories (scan only)
        t100mb_all   => "../../test-data/100MB",        // 167 files, 433 MB, 100,000 directories

        // test-data/512MB
        t512mb_1kb   => "../../test-data/512MB/1KB",    // 524,288 files
        t512mb_4kb   => "../../test-data/512MB/4KB",    // 131,072 files
        t512mb_16kb  => "../../test-data/512MB/16KB",   // 32,768 files
        t512mb_64kb  => "../../test-data/512MB/64KB",   // 8,192 files
        t512mb_256kb => "../../test-data/512MB/256KB",  // 2,048 files
        t512mb_1mb   => "../../test-data/512MB/1MB",    // 512 files
        t512mb_8mb   => "../../test-data/512MB/8MB",    // 64 files
        t512mb_32mb  => "../../test-data/512MB/32MB",   // 16 files
        t512mb_64mb  => "../../test-data/512MB/64MB",   // 8 files
        t512mb_dirs  => "../../test-data/512MB/Dirs",   // 1,000,000 empty directories (scan only)
        t512mb_all   => "../../test-data/512MB",        // ~700k files, 1M directories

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

        // test-data/Mixed: very many tiny files, so these are slow
        tmixed_4b    => "../../test-data/Mixed/4B",     // ~1.78M files
        tmixed_32b   => "../../test-data/Mixed/32B",
        tmixed_50b   => "../../test-data/Mixed/50B",
        tmixed_512b  => "../../test-data/Mixed/512B",
        tmixed_1kb   => "../../test-data/Mixed/1KB",    // 102,400 files
        tmixed_4kb   => "../../test-data/Mixed/4KB",
        tmixed_16kb  => "../../test-data/Mixed/16KB",   // 6,400 files
        tmixed_all   => "../../test-data/Mixed",

        // Left out (empty): test-data/10GB, test-data/Dirs, 1GB/Dirs, 512MB/"No Permission"
    },
}

// ============================================================================
// Running a benchmark
// ============================================================================

const RESULTS_FILE: &str = "data/bench_results.csv";

/// Runs benchmarks one at a time, even without `--test-threads=1`.
static BENCHMARK_LOCK: Mutex<()> = Mutex::new(());

/// What one run measured.
#[derive(Default)]
struct Measurement {
    files: usize,
    total_bytes: u64,
    scan: Duration,
    read_upload: Duration,
}

impl Measurement {
    fn total(&self) -> Duration {
        self.scan + self.read_upload
    }

    /// Read + upload throughput in megabits per second (scan time not included).
    fn mbps(&self) -> f64 {
        per_second(self.total_bytes as f64 * 8.0 / 1_000_000.0, self.read_upload)
    }

    /// Files read + uploaded per second (scan time not included).
    fn files_per_sec(&self) -> f64 {
        per_second(self.files as f64, self.read_upload)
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

fn run_benchmark(case: Case, scenario: Scenario) {
    // If an earlier benchmark panicked, the lock is poisoned. Carry on anyway.
    let _lock = BENCHMARK_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let config = Arc::new(Config {
        data_read_size_mb: case.data_read_size_mb,
        reader_threads: case.reader_threads,
        reader_channel_limit: case.reader_channel_limit,
        uploader_threads: case.uploader_threads,
        scanner_threads: case.scanner_threads,
        scanner_channel_limit: case.scanner_channel_limit,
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

/// Scans, then reads and uploads, once. On error, returns what was measured so far.
async fn run_once(config: Arc<Config>) -> (Measurement, Option<String>) {
    let mut measurement = Measurement::default();

    if !Path::new(config.directory).is_dir() {
        return (measurement, Some(format!("directory {} does not exist", config.directory)));
    }

    // 1. Scan
    let start = Instant::now();
    let scanned = scanner::get_files_list(Arc::clone(&config), Default::default()).await;
    measurement.scan = start.elapsed();

    let files = match scanned {
        Ok(files) => files,
        Err(e) => return (measurement, Some(format!("scan failed: {e}"))),
    };
    measurement.files = files.len();

    // Folders with no files (the Dirs scenarios) only measure the scan
    if files.is_empty() {
        return (measurement, None);
    }

    // Total size, counted between the two timed stages
    measurement.total_bytes = files.iter().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();

    // 2. Read + upload
    let start = Instant::now();
    let outcome = file_reader::read_and_upload(files, Arc::clone(&config), Default::default(), Default::default()).await;
    measurement.read_upload = start.elapsed();

    (measurement, outcome.err().map(|e| format!("read/upload failed: {e}")))
}

// ============================================================================
// Results
// ============================================================================

/// One CSV row as (column, value) pairs, so the header and the values can't get out of step.
fn csv_columns(
    case: &Case,
    scenario: &Scenario,
    iteration: usize,
    m: &Measurement,
    error: Option<&str>,
) -> Vec<(&'static str, String)> {
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    vec![
        ("timestamp", timestamp.to_string()),
        ("case", case.name.to_string()),
        ("scenario", scenario.name.to_string()),
        ("iteration", iteration.to_string()),
        ("status", if error.is_some() { "error" } else { "ok" }.to_string()),
        // Settings
        ("data_read_size_mb", case.data_read_size_mb.to_string()),
        ("reader_threads", case.reader_threads.to_string()),
        ("reader_channel_limit", case.reader_channel_limit.to_string()),
        ("uploader_threads", case.uploader_threads.to_string()),
        ("scanner_threads", case.scanner_threads.to_string()),
        ("scanner_channel_limit", case.scanner_channel_limit.to_string()),
        ("max_memory_used_mb", case.max_memory_used_mb.to_string()),
        ("bandwidth_limit_mbps", case.bandwidth_limit_mbps.to_string()),
        // Results
        ("files", m.files.to_string()),
        ("total_bytes", m.total_bytes.to_string()),
        ("scan_secs", format!("{:.3}", m.scan.as_secs_f64())),
        ("read_upload_secs", format!("{:.3}", m.read_upload.as_secs_f64())),
        ("total_secs", format!("{:.3}", m.total().as_secs_f64())),
        ("mbps", format!("{:.2}", m.mbps())),
        ("files_per_sec", format!("{:.2}", m.files_per_sec())),
        ("error", csv_field(error.unwrap_or(""))),
    ]
}

fn save_result(case: &Case, scenario: &Scenario, iteration: usize, m: &Measurement, error: Option<&str>) {
    eprintln!(
        "[BENCH] {} / {} #{iteration} | {} files, {} bytes | scan {:.2?}, read+upload {:.2?}, total {:.2?} | {:.2} Mbps, {:.1} files/s{}",
        case.name,
        scenario.name,
        m.files,
        m.total_bytes,
        m.scan,
        m.read_upload,
        m.total(),
        m.mbps(),
        m.files_per_sec(),
        error.map(|e| format!(" | ERROR: {e}")).unwrap_or_default(),
    );

    let columns = csv_columns(case, scenario, iteration, m, error);
    let header: Vec<&str> = columns.iter().map(|(name, _)| *name).collect();
    let values: Vec<&str> = columns.iter().map(|(_, value)| value.as_str()).collect();

    let mut file = open_results_file(&header.join(","));
    writeln!(file, "{}", values.join(",")).expect("failed to write benchmark result");
}

/// Opens the results file for appending and writes the header if the file is new.
/// A file with a different header (older columns) is renamed aside, so the layouts don't mix.
fn open_results_file(header: &str) -> File {
    let path = Path::new(RESULTS_FILE);
    fs::create_dir_all(path.parent().unwrap()).expect("failed to create data directory");

    if path.exists() {
        let existing_header = File::open(path)
            .ok()
            .and_then(|f| BufReader::new(f).lines().next())
            .and_then(|line| line.ok());

        if existing_header.as_deref() != Some(header) {
            let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
            let renamed = path.with_file_name(format!("bench_results.old-{timestamp}.csv"));
            fs::rename(path, &renamed).expect("failed to rename old results file");
        }
    }

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("failed to open results file");

    if file.metadata().map(|m| m.len() == 0).unwrap_or(true) {
        writeln!(file, "{header}").expect("failed to write CSV header");
    }

    file
}

/// Quotes a CSV value if it has a comma, quote or newline.
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

#[test]
fn csv_field_escapes_special_characters() {
    assert_eq!(csv_field("2KB x 15k"), "2KB x 15k");
    assert_eq!(csv_field("a,b"), "\"a,b\"");
    assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_field("line\nbreak"), "\"line\nbreak\"");
}
