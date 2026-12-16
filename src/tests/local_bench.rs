//! Settings benchmarks. Each changes one setting at a time from BASE and compares each run with BASE.
//! Scanner settings are compared on the scan-only (Dirs) folders, the others on folders with files.
//!
//!   cargo test --release -- --ignored --nocapture local_settings    # local fake server, no network
//!   cargo test --release -- --ignored --nocapture local_extremes    # very small and very large values
//!   cargo test --release -- --ignored --nocapture local_bandwidth   # local server with 40 ms latency
//!   cargo test --release -- --ignored --nocapture real_bandwidth    # the real Azure URLs (uploads real data)
//!
//! Every result is printed and also added as a row to `data/sweep_results.csv`, for graphs.

use std::{
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{
    config::Config,
    run_backup,
    stats::Stats,
    tests::{
        csv::{append_row, csv_field},
        support::{leak, start_server, start_server_with_delay},
    },
};

// (name, folder, runs per setting, scan only). Scan-only folders have no files, so they only
// measure the scanner, and the scanner settings are only compared there.
const SCENARIOS: &[(&str, &str, usize, bool)] = &[
    ("100MB/1MB", "../../test-data/100MB/1MB", 3, false),
    ("1GB/64MB", "../../test-data/1GB/64MB", 3, false),
    ("1GB/256MB", "../../test-data/1GB/256MB", 3, false),
    ("Mixed/16KB", "../../test-data/Mixed/16KB", 3, false),
    ("Mixed/1KB", "../../test-data/Mixed/1KB", 3, false),
    ("100MB/Dirs", "../../test-data/100MB/Dirs", 3, true),
    ("512MB/Dirs", "../../test-data/512MB/Dirs", 2, true),
];

#[derive(Clone, Copy)]
struct Settings {
    chunk_read_size_kb: u64,
    reader_threads: usize,
    reader_to_uploader_channel_limit: usize,
    uploader_threads: usize,
    max_memory_used_mb: usize,
    scanner_to_reader_channel_limit: usize,
    scanner_threads: usize,
    scanner_channel_limit: usize,
}

// The current config.rs values
const BASE: Settings = Settings {
    chunk_read_size_kb: 4096,
    reader_threads: 64,
    reader_to_uploader_channel_limit: 16,
    uploader_threads: 64,
    max_memory_used_mb: 4096,
    scanner_to_reader_channel_limit: 256,
    scanner_threads: 32,
    scanner_channel_limit: 8,
};

// name, is a scanner setting, values to try, how to apply a value
type Tunable = (&'static str, bool, &'static [usize], fn(&mut Settings, usize));

// Memory (4096 MB) and bandwidth (uncapped) stay fixed
const TUNABLES: &[Tunable] = &[
    ("chunk_read_size_kb", false, &[1024, 2048, 4096, 8192, 16384, 32768], |s, v| s.chunk_read_size_kb = v as u64),
    ("reader_threads", false, &[8, 16, 32, 64, 128, 256], |s, v| s.reader_threads = v),
    ("reader_to_uploader_channel_limit", false, &[1, 4, 16, 64, 256, 1024], |s, v| s.reader_to_uploader_channel_limit = v),
    ("uploader_threads", false, &[4, 8, 16, 32, 64, 128, 256], |s, v| s.uploader_threads = v),
    ("scanner_to_reader_channel_limit", false, &[1, 16, 256, 1024], |s, v| s.scanner_to_reader_channel_limit = v),
    ("scanner_threads", true, &[1, 4, 8, 16, 32, 64, 128], |s, v| s.scanner_threads = v),
    ("scanner_channel_limit", true, &[1, 2, 8, 64, 256], |s, v| s.scanner_channel_limit = v),
];

// BASE, then one change from BASE per entry
fn variations(tunables: &[Tunable], scanner: bool) -> Vec<(String, Settings)> {
    let mut all = vec![("BASE".to_string(), BASE)];
    for (name, is_scanner, values, apply) in tunables {
        if *is_scanner != scanner {
            continue;
        }
        for &value in *values {
            let mut settings = BASE;
            apply(&mut settings, value);
            all.push((format!("{name}={value}"), settings));
        }
    }
    all
}

fn config(settings: Settings, directory: &'static str, url: &'static str, bandwidth_mbps: u32) -> Arc<Config> {
    Arc::new(Config {
        chunk_read_size_kb: settings.chunk_read_size_kb,
        reader_threads: settings.reader_threads,
        reader_to_uploader_channel_limit: settings.reader_to_uploader_channel_limit,
        uploader_threads: settings.uploader_threads,
        upload_enabled: true,
        batch_uploads: false,
        bag_size_kb: 512,
        tokio_fs_reader: false,
        brief_stats: false,
        max_memory_used_mb: settings.max_memory_used_mb,
        scanner_to_reader_channel_limit: settings.scanner_to_reader_channel_limit,
        scanner_threads: settings.scanner_threads,
        scanner_channel_limit: settings.scanner_channel_limit,
        bandwidth_limit_mbps: bandwidth_mbps,
        directory,
        sas_url_pool: leak(vec![url].into_boxed_slice()),
    })
}

struct Run {
    secs: f64,
    files: u64,
    dirs: u64,
    bytes: u64,
}

fn run_once(config: Arc<Config>) -> Result<Run, String> {
    run_once_with_timeout(config, Duration::from_secs(900))
}

fn run_once_with_timeout(config: Arc<Config>, timeout: Duration) -> Result<Run, String> {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let stats = Stats::default();
    let start = Instant::now();
    // A run that is stuck is reported as an error, so the sweep goes on
    let result = runtime.block_on(async { tokio::time::timeout(timeout, run_backup(config, stats.clone())).await });
    let secs = start.elapsed().as_secs_f64();
    runtime.shutdown_background();
    let load = |counter: &std::sync::atomic::AtomicU64| counter.load(Ordering::Relaxed);
    result
        .map_err(|_| {
            format!(
                "timed out after {timeout:?} (stuck). Scanned {} files, read {} chunks, uploaded {} chunks",
                load(&stats.scanner.total_files),
                load(&stats.reader.total_chunks_read),
                load(&stats.uploader.total_upload_chunks)
            )
        })?
        .map_err(|e| e.to_string())?;
    let failed = stats.uploader.failed_uploads.load(Ordering::Relaxed);
    if failed > 0 {
        return Err(format!("{failed} uploads failed"));
    }
    Ok(Run {
        secs,
        files: stats.scanner.total_files.load(Ordering::Relaxed),
        dirs: stats.scanner.directories_found.load(Ordering::Relaxed),
        bytes: stats.uploader.total_bytes_uploaded.load(Ordering::Relaxed),
    })
}

const RESULTS_FILE: &str = "data/sweep_results.csv";

fn describe(s: Settings) -> String {
    format!(
        "chunk {} KB, readers {}, reader->uploader channel {}, uploaders {}, scanner->reader channel {}, scanner threads {}, scanner channel {}",
        s.chunk_read_size_kb, s.reader_threads, s.reader_to_uploader_channel_limit, s.uploader_threads, s.scanner_to_reader_channel_limit, s.scanner_threads, s.scanner_channel_limit
    )
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    values[values.len() / 2]
}

// Where a table of results comes from. Every row of it goes to the CSV with these values
struct Table<'a> {
    source: &'a str,   // the test
    server: &'a str,   // "local", "local_40ms" or "real"
    scenario: &'a str, // the folder
    bandwidth_mbps: u32,
    runs: usize, // runs per setting, the median time is used
}

// Runs one setting `runs` times. Returns the median time and the counts of the last run
fn measure(runs: usize, make_config: impl Fn() -> Arc<Config>) -> Result<(f64, Run), String> {
    let mut times = Vec::new();
    let mut last = None;
    for _ in 0..runs {
        let run = run_once(make_config())?;
        times.push(run.secs);
        last = Some(run);
    }
    Ok((median(times), last.unwrap()))
}

// Runs every setting on one folder, prints a row for it and adds it to the CSV
fn run_table(table: &Table, settings_list: Vec<(String, Settings)>, make_config: impl Fn(Settings) -> Arc<Config>) {
    println!("{:34} {:>8} {:>9} {:>9} {:>10} {:>10} {:>8}", "setting", "secs", "Mbps", "of limit", "files/s", "dirs/s", "vs BASE");
    let mut base_secs = 0.0;
    for (label, settings) in settings_list {
        let result = measure(table.runs, || make_config(settings));
        save_row(table, &label, settings, &result);
        match result {
            Ok((secs, run)) => {
                if label == "BASE" {
                    base_secs = secs;
                }
                let mbps = run.bytes as f64 * 8.0 / 1e6 / secs;
                let of_limit = if table.bandwidth_mbps >= 100_000 { "-".to_string() } else { format!("{:.0}%", mbps / table.bandwidth_mbps as f64 * 100.0) };
                println!(
                    "{label:34} {secs:>8.2} {mbps:>9.1} {of_limit:>9} {:>10.0} {:>10.0} {:>+7.0}%",
                    run.files as f64 / secs,
                    run.dirs as f64 / secs,
                    (secs / base_secs - 1.0) * 100.0,
                );
            }
            Err(e) => println!("{label:34} ERROR: {e}"),
        }
    }
}

// One row of data/sweep_results.csv. The label is "BASE" or "<tunable>=<value>". Every row also
// has all the settings, so any setting can be put on a graph. Bandwidth 100000 means no limit
fn save_row(table: &Table, label: &str, s: Settings, result: &Result<(f64, Run), String>) {
    let (tunable, value) = match label.strip_prefix("grid ") {
        Some(values) => ("grid", values), // "grid <chunk>/<uploaders>/<readers>"
        None => label.split_once('=').unwrap_or((label, "")),
    };
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let (status, files, bytes, secs, mbps, files_per_sec, dirs_per_sec, error) = match result {
        Ok((secs, run)) => (
            "ok",
            run.files.to_string(),
            run.bytes.to_string(),
            format!("{secs:.3}"),
            format!("{:.2}", run.bytes as f64 * 8.0 / 1e6 / secs),
            format!("{:.2}", run.files as f64 / secs),
            format!("{:.2}", run.dirs as f64 / secs),
            String::new(),
        ),
        Err(e) => ("error", String::new(), String::new(), String::new(), String::new(), String::new(), String::new(), csv_field(e)),
    };
    append_row(
        RESULTS_FILE,
        &[
            ("timestamp", timestamp.to_string()),
            ("source", table.source.to_string()),
            ("server", table.server.to_string()),
            ("scenario", table.scenario.to_string()),
            ("label", label.to_string()),
            ("tunable", tunable.to_string()),
            ("value", value.to_string()),
            ("runs", table.runs.to_string()),
            ("status", status.to_string()),
            ("chunk_read_size_kb", s.chunk_read_size_kb.to_string()),
            ("reader_threads", s.reader_threads.to_string()),
            ("reader_to_uploader_channel_limit", s.reader_to_uploader_channel_limit.to_string()),
            ("uploader_threads", s.uploader_threads.to_string()),
            ("scanner_to_reader_channel_limit", s.scanner_to_reader_channel_limit.to_string()),
            ("scanner_threads", s.scanner_threads.to_string()),
            ("scanner_channel_limit", s.scanner_channel_limit.to_string()),
            ("max_memory_used_mb", s.max_memory_used_mb.to_string()),
            ("bandwidth_limit_mbps", table.bandwidth_mbps.to_string()),
            ("files", files),
            ("total_bytes", bytes),
            ("median_secs", secs),
            ("mbps", mbps),
            ("files_per_sec", files_per_sec),
            ("dirs_per_sec", dirs_per_sec),
            ("error", error),
        ],
    );
}

fn sweep(source: &str, tunables: &[Tunable]) {
    sweep_on(source, tunables, SCENARIOS);
}

fn sweep_on(source: &str, tunables: &[Tunable], scenarios: &[(&str, &'static str, usize, bool)]) {
    // The server runs on its own runtime so it doesn't take threads from the pipeline
    let server_runtime = tokio::runtime::Runtime::new().unwrap();
    let server = server_runtime.block_on(start_server(&[201]));

    println!("Fixed: max_memory_used_mb={}, bandwidth uncapped. BASE = {} (changed one at a time)", BASE.max_memory_used_mb, describe(BASE));
    for (name, _, values, _) in tunables {
        println!("  {name}: {values:?}");
    }

    for (name, directory, runs, scan_only) in scenarios {
        if !std::path::Path::new(directory).is_dir() {
            println!("\n{name}: folder {directory} not found, skipped");
            continue;
        }
        println!("\n=== {name} ({runs} runs each, median) ===");
        let table = Table { source, server: "local", scenario: name, bandwidth_mbps: 100_000, runs: *runs };
        run_table(&table, variations(tunables, *scan_only), |settings| config(settings, directory, server.url, 100_000));
    }
    std::thread::sleep(Duration::from_millis(100));
}

#[test]
#[ignore]
fn local_settings() {
    sweep("local_settings", TUNABLES);
}

// The settings that showed no effect, with very small and very large values
#[test]
#[ignore]
fn local_extremes() {
    const EXTREMES: &[Tunable] = &[
        ("reader_threads", false, &[1, 2, 4096], |s, v| s.reader_threads = v),
        ("reader_to_uploader_channel_limit", false, &[1, 2, 1_000_000], |s, v| s.reader_to_uploader_channel_limit = v),
        ("scanner_to_reader_channel_limit", false, &[1, 2, 1_000_000], |s, v| s.scanner_to_reader_channel_limit = v),
        ("scanner_channel_limit", true, &[1, 2, 1_000_000], |s, v| s.scanner_channel_limit = v),
    ];
    sweep("local_extremes", EXTREMES);
}

// Many values of every setting on files of all sizes, for graphs. Takes about an hour
#[test]
#[ignore]
fn local_full() {
    const FULL: &[Tunable] = &[
        ("chunk_read_size_kb", false, &[1024, 2048, 4096, 8192, 16384, 32768, 65536], |s, v| s.chunk_read_size_kb = v as u64),
        ("reader_threads", false, &[1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024], |s, v| s.reader_threads = v),
        ("reader_to_uploader_channel_limit", false, &[1, 2, 4, 16, 64, 256, 1024, 4096], |s, v| s.reader_to_uploader_channel_limit = v),
        ("uploader_threads", false, &[1, 2, 4, 8, 16, 24, 32, 48, 64, 96, 128, 256, 512], |s, v| s.uploader_threads = v),
        ("scanner_to_reader_channel_limit", false, &[1, 4, 16, 64, 256, 1024, 4096], |s, v| s.scanner_to_reader_channel_limit = v),
        ("scanner_threads", true, &[1, 2, 4, 8, 16, 32, 64, 128, 256], |s, v| s.scanner_threads = v),
        ("scanner_channel_limit", true, &[1, 2, 4, 8, 16, 64, 256, 1024], |s, v| s.scanner_channel_limit = v),
    ];
    // large, medium, small and very small files, then the scan-only folders
    const FULL_SCENARIOS: &[(&str, &str, usize, bool)] = &[
        ("1GB/256MB", "../../test-data/1GB/256MB", 3, false),
        ("1GB/64MB", "../../test-data/1GB/64MB", 3, false),
        ("1GB/4MB", "../../test-data/1GB/4MB", 3, false),
        ("100MB/1MB", "../../test-data/100MB/1MB", 3, false),
        ("1GB/128KB", "../../test-data/1GB/128KB", 3, false),
        ("Mixed/16KB", "../../test-data/Mixed/16KB", 3, false),
        ("Mixed/4KB", "../../test-data/Mixed/4KB", 3, false),
        ("Mixed/1KB", "../../test-data/Mixed/1KB", 3, false),
        ("Mixed/512B", "../../test-data/Mixed/512B", 3, false),
        ("100MB/Dirs", "../../test-data/100MB/Dirs", 3, true),
        ("512MB/Dirs", "../../test-data/512MB/Dirs", 3, true),
    ];
    sweep_on("local_full", FULL, FULL_SCENARIOS);
}

// Every combination of chunk size, uploader threads and reader threads, to see how they affect
// each other. 90 combinations on each folder with files, about 1.5 hours
#[test]
#[ignore]
fn local_grid() {
    const SCENARIOS: &[(&str, &str)] = &[
        ("1GB/256MB", "../../test-data/1GB/256MB"),
        ("1GB/64MB", "../../test-data/1GB/64MB"),
        ("1GB/4MB", "../../test-data/1GB/4MB"),
        ("100MB/1MB", "../../test-data/100MB/1MB"),
        ("1GB/128KB", "../../test-data/1GB/128KB"),
        ("Mixed/16KB", "../../test-data/Mixed/16KB"),
        ("Mixed/4KB", "../../test-data/Mixed/4KB"),
        ("Mixed/1KB", "../../test-data/Mixed/1KB"),
        ("Mixed/512B", "../../test-data/Mixed/512B"),
    ];
    let mut grid = vec![("BASE".to_string(), BASE)];
    for chunk in [1024, 2048, 4096, 8192, 16384] {
        for uploaders in [4, 8, 16, 32, 64, 128] {
            for readers in [8, 64, 256] {
                let settings = Settings { chunk_read_size_kb: chunk, uploader_threads: uploaders, reader_threads: readers, ..BASE };
                grid.push((format!("grid {chunk}/{uploaders}/{readers}"), settings));
            }
        }
    }

    let server_runtime = tokio::runtime::Runtime::new().unwrap();
    let server = server_runtime.block_on(start_server(&[201]));
    println!("Grid of chunk MB / uploaders / readers. Other settings as BASE = {}", describe(BASE));
    for (name, directory) in SCENARIOS {
        if !std::path::Path::new(directory).is_dir() {
            println!("\n{name}: folder {directory} not found, skipped");
            continue;
        }
        println!("\n=== {name} (3 runs each, median) ===");
        let table = Table { source: "local_grid", server: "local", scenario: name, bandwidth_mbps: 100_000, runs: 3 };
        run_table(&table, grid.clone(), |settings| config(settings, directory, server.url, 100_000));
    }
}

const BANDWIDTH_TUNABLES: &[Tunable] = &[
    ("chunk_read_size_kb", false, &[1024, 2048, 4096, 8192, 16384], |s, v| s.chunk_read_size_kb = v as u64),
    ("uploader_threads", false, &[16, 32, 64, 128, 256], |s, v| s.uploader_threads = v),
];

// Same settings under different bandwidth limits, with 40 ms of latency per request like the real
// network. Shows whether the best settings depend on the bandwidth.
#[test]
#[ignore]
fn local_bandwidth() {
    const BANDWIDTHS_MBPS: &[u32] = &[40, 100, 400, 1000];
    // (name, folder). 6,400 small files, 100 files, 4 big files
    const FOLDERS: &[(&str, &str)] = &[
        ("Mixed/16KB", "../../test-data/Mixed/16KB"),
        ("100MB/1MB", "../../test-data/100MB/1MB"),
        ("100MB/32MB", "../../test-data/100MB/32MB"),
    ];

    let server_runtime = tokio::runtime::Runtime::new().unwrap();
    let server = server_runtime.block_on(start_server_with_delay(&[201], Duration::from_millis(40)));

    println!("Server delay 40 ms per request. Memory fixed at {} MB. BASE = {}", BASE.max_memory_used_mb, describe(BASE));
    for &bandwidth in BANDWIDTHS_MBPS {
        for (name, directory) in FOLDERS {
            println!("\n=== {bandwidth} Mbps limit, {name} ===");
            let table = Table { source: "local_bandwidth", server: "local_40ms", scenario: name, bandwidth_mbps: bandwidth, runs: 1 };
            run_table(&table, variations(BANDWIDTH_TUNABLES, false), |settings| config(settings, directory, server.url, bandwidth));
        }
    }
}

// The real Azure URLs from Config::new() with the given settings
fn real_config(settings: Settings, directory: &'static str, bandwidth_mbps: u32) -> Arc<Config> {
    let mut config = Config::new();
    config.chunk_read_size_kb = settings.chunk_read_size_kb;
    config.reader_threads = settings.reader_threads;
    config.reader_to_uploader_channel_limit = settings.reader_to_uploader_channel_limit;
    config.uploader_threads = settings.uploader_threads;
    config.max_memory_used_mb = settings.max_memory_used_mb;
    config.scanner_to_reader_channel_limit = settings.scanner_to_reader_channel_limit;
    config.scanner_threads = settings.scanner_threads;
    config.scanner_channel_limit = settings.scanner_channel_limit;
    config.bandwidth_limit_mbps = bandwidth_mbps;
    config.directory = directory;
    Arc::new(config)
}

// The same settings under different bandwidth limits against the real Azure URLs.
// This uploads real data, so run it only when you mean to. Failed uploads print the request URL,
// so don't share the raw output.
#[test]
#[ignore]
fn real_bandwidth() {
    const BANDWIDTHS_MBPS: &[u32] = &[8, 20, 50, 100, 200];
    // (name, folder). 100 files, 6,400 small files
    const FOLDERS: &[(&str, &str)] = &[("100MB/1MB", "../../test-data/100MB/1MB"), ("Mixed/16KB", "../../test-data/Mixed/16KB")];
    const TRIED: &[Tunable] = &[
        ("chunk_read_size_kb", false, &[1024, 2048, 8192], |s, v| s.chunk_read_size_kb = v as u64),
        ("uploader_threads", false, &[8, 32, 128, 256], |s, v| s.uploader_threads = v),
    ];

    println!("Real network. Memory fixed at {} MB. BASE = {}", BASE.max_memory_used_mb, describe(BASE));
    for &bandwidth in BANDWIDTHS_MBPS {
        for (name, directory) in FOLDERS {
            println!("\n=== {bandwidth} Mbps limit, {name} ===");
            let table = Table { source: "real_bandwidth", server: "real", scenario: name, bandwidth_mbps: bandwidth, runs: 1 };
            run_table(&table, variations(TRIED, false), |settings| real_config(settings, directory, bandwidth));
        }
    }
}

// Follow-up to real_bandwidth: big files, and repeated runs (median of 3) of the small file rows
// that differed between uploader counts.
#[test]
#[ignore]
fn real_bandwidth_more() {
    // (folder name, folder, bandwidths, runs per setting, tunables)
    let parts: Vec<(&str, &'static str, &[u32], usize, &[Tunable])> = vec![
        (
            "100MB/32MB", // 4 big files
            "../../test-data/100MB/32MB",
            &[50, 100, 200],
            1,
            &[
                ("chunk_read_size_kb", false, &[1024, 2048, 8192, 32768], |s, v| s.chunk_read_size_kb = v as u64),
                ("uploader_threads", false, &[8, 32, 128], |s, v| s.uploader_threads = v),
            ],
        ),
        (
            "Mixed/16KB", // 6,400 small files
            "../../test-data/Mixed/16KB",
            &[100, 200],
            3,
            &[("uploader_threads", false, &[8, 32, 128, 256], |s, v| s.uploader_threads = v)],
        ),
    ];

    println!("Real network. Memory fixed at {} MB. BASE = {}", BASE.max_memory_used_mb, describe(BASE));
    for (name, directory, bandwidths, runs, tried) in parts {
        for &bandwidth in bandwidths {
            println!("\n=== {bandwidth} Mbps limit, {name} ({runs} runs, median) ===");
            let table = Table { source: "real_bandwidth_more", server: "real", scenario: name, bandwidth_mbps: bandwidth, runs };
            run_table(&table, variations(tried, false), |settings| real_config(settings, directory, bandwidth));
        }
    }
}

// Real Azure upload with the bandwidth limited to 1, 2, 5 and 10 MB/s (8, 16, 40 and 80 Mbps),
// some settings only, on large, medium, small and very small files. Uploads real data (about
// 14 GB) and takes hours, so run it only when you mean to.
#[test]
#[ignore]
fn real_limited() {
    const BANDWIDTHS_MBPS: &[u32] = &[8, 16, 40, 80];
    const FOLDERS: &[(&str, &str)] = &[
        ("100MB/32MB", "../../test-data/100MB/32MB"),
        ("100MB/1MB", "../../test-data/100MB/1MB"),
        ("Mixed/16KB", "../../test-data/Mixed/16KB"),
        ("Mixed/1KB", "../../test-data/Mixed/1KB"),
    ];
    const TRIED: &[Tunable] = &[
        ("chunk_read_size_kb", false, &[1024, 2048, 8192, 32768], |s, v| s.chunk_read_size_kb = v as u64),
        ("uploader_threads", false, &[4, 8, 16, 64, 128], |s, v| s.uploader_threads = v),
        ("reader_threads", false, &[8, 256], |s, v| s.reader_threads = v),
    ];

    println!("Real network. Memory fixed at {} MB. BASE = {}", BASE.max_memory_used_mb, describe(BASE));
    for &bandwidth in BANDWIDTHS_MBPS {
        for (name, directory) in FOLDERS {
            println!("\n=== {bandwidth} Mbps limit ({} MB/s), {name} ===", bandwidth / 8);
            let table = Table { source: "real_limited", server: "real", scenario: name, bandwidth_mbps: bandwidth, runs: 1 };
            run_table(&table, variations(TRIED, false), |settings| real_config(settings, directory, bandwidth));
        }
    }
}
