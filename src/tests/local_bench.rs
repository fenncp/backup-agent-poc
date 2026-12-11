//! Settings benchmark against a local fake server, so the network doesn't hide the differences.
//! Changes one setting at a time from BASE and compares each run with BASE.
//! Scanner settings are compared on the scan-only (Dirs) folders, the others on folders with files.
//!
//!   cargo test --release -- --ignored --nocapture local_settings
//!
//! `real_bandwidth` at the end of this file is the same kind of sweep against the real Azure URLs.

use std::{
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};

use crate::{
    config::Config,
    run_backup,
    stats::Stats,
    tests::support::{leak, start_server, start_server_with_delay},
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
    data_read_size_mb: u64,
    reader_threads: usize,
    reader_channel_limit: usize,
    uploader_threads: usize,
    max_memory_used_mb: usize,
    files_channel_limit: usize,
    scanner_threads: usize,
    scanner_channel_limit: usize,
}

// The current config.rs values
const BASE: Settings = Settings {
    data_read_size_mb: 4,
    reader_threads: 64,
    reader_channel_limit: 16,
    uploader_threads: 64,
    max_memory_used_mb: 4096,
    files_channel_limit: 256,
    scanner_threads: 32,
    scanner_channel_limit: 8,
};

// name, is a scanner setting, values to try, how to apply a value
type Tunable = (&'static str, bool, &'static [usize], fn(&mut Settings, usize));

// Memory (4096 MB) and bandwidth (uncapped) stay fixed
const TUNABLES: &[Tunable] = &[
    ("data_read_size_mb", false, &[1, 2, 4, 8, 16, 32], |s, v| s.data_read_size_mb = v as u64),
    ("reader_threads", false, &[8, 16, 32, 64, 128, 256], |s, v| s.reader_threads = v),
    ("reader_channel_limit", false, &[1, 4, 16, 64, 256, 1024], |s, v| s.reader_channel_limit = v),
    ("uploader_threads", false, &[4, 8, 16, 32, 64, 128, 256], |s, v| s.uploader_threads = v),
    ("files_channel_limit", false, &[1, 16, 256, 1024], |s, v| s.files_channel_limit = v),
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
        chunk_read_size_mb: settings.data_read_size_mb,
        reader_threads: settings.reader_threads,
        reader_to_uploader_channel_limit: settings.reader_channel_limit,
        uploader_threads: settings.uploader_threads,
        max_memory_used_mb: settings.max_memory_used_mb,
        scanner_to_reader_channel_limit: settings.files_channel_limit,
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
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let stats = Stats::default();
    let start = Instant::now();
    let result = runtime.block_on(run_backup(config, stats.clone()));
    let secs = start.elapsed().as_secs_f64();
    result.map_err(|e| e.to_string())?;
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

fn describe(s: Settings) -> String {
    format!(
        "read {} MB, readers {}, reader chan {}, uploaders {}, files chan {}, scanner threads {}, scanner chan {}",
        s.data_read_size_mb, s.reader_threads, s.reader_channel_limit, s.uploader_threads, s.files_channel_limit, s.scanner_threads, s.scanner_channel_limit
    )
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    values[values.len() / 2]
}

fn sweep(tunables: &[Tunable]) {
    // The server runs on its own runtime so it doesn't take threads from the pipeline
    let server_runtime = tokio::runtime::Runtime::new().unwrap();
    let server = server_runtime.block_on(start_server(&[201]));

    println!("Fixed: max_memory_used_mb=4096, bandwidth uncapped. BASE = {} (changed one at a time)", describe(BASE));
    for (name, _, values, _) in tunables {
        println!("  {name}: {values:?}");
    }

    for (name, directory, iterations, scan_only) in SCENARIOS {
        if !std::path::Path::new(directory).is_dir() {
            println!("\n{name}: folder {directory} not found, skipped");
            continue;
        }
        println!("\n=== {name} ({iterations} runs each, median) ===");
        println!("{:34} {:>8} {:>9} {:>10} {:>10} {:>8}", "setting", "median s", "MB/s", "files/s", "dirs/s", "vs BASE");

        let mut base_secs = 0.0;
        for (label, settings) in variations(tunables, *scan_only) {
            let mut times = Vec::new();
            let (mut files, mut dirs, mut bytes) = (0, 0, 0);
            let mut error = None;
            for _ in 0..*iterations {
                match run_once(config(settings, directory, server.url, 100_000)) {
                    Ok(run) => {
                        times.push(run.secs);
                        (files, dirs, bytes) = (run.files, run.dirs, run.bytes);
                    }
                    Err(e) => {
                        error = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = error {
                println!("{label:34} ERROR: {e}");
                continue;
            }
            let secs = median(times);
            if label == "BASE" {
                base_secs = secs;
            }
            println!(
                "{label:34} {secs:>8.2} {:>9.0} {:>10.0} {:>10.0} {:>+7.0}%",
                bytes as f64 / 1e6 / secs,
                files as f64 / secs,
                dirs as f64 / secs,
                (secs / base_secs - 1.0) * 100.0,
            );
        }
    }
    std::thread::sleep(Duration::from_millis(100));
}

#[test]
#[ignore]
fn local_settings() {
    sweep(TUNABLES);
}

// The settings that showed no effect, with very small and very large values
//
//   cargo test --release -- --ignored --nocapture local_extremes
#[test]
#[ignore]
fn local_extremes() {
    const EXTREMES: &[Tunable] = &[
        ("reader_threads", false, &[1, 2, 4096], |s, v| s.reader_threads = v),
        ("reader_channel_limit", false, &[1, 2, 1_000_000], |s, v| s.reader_channel_limit = v),
        ("files_channel_limit", false, &[1, 2, 1_000_000], |s, v| s.files_channel_limit = v),
        ("scanner_channel_limit", true, &[1, 2, 1_000_000], |s, v| s.scanner_channel_limit = v),
    ];
    sweep(EXTREMES);
}

// Same settings under different bandwidth limits, with 40 ms of latency per request like the real
// network. Shows whether the best settings depend on the bandwidth.
//
//   cargo test --release -- --ignored --nocapture local_bandwidth
#[test]
#[ignore]
fn local_bandwidth() {
    const BANDWIDTHS_MBPS: &[u32] = &[40, 100, 400, 1000];
    const FOLDERS: &[(&str, &str)] = &[
        ("Mixed/16KB (6,400 small files)", "../../test-data/Mixed/16KB"),
        ("100MB/1MB (100 files)", "../../test-data/100MB/1MB"),
        ("100MB/32MB (4 big files)", "../../test-data/100MB/32MB"),
    ];
    const TRIED: &[Tunable] = &[
        ("data_read_size_mb", false, &[1, 2, 4, 8, 16], |s, v| s.data_read_size_mb = v as u64),
        ("uploader_threads", false, &[16, 32, 64, 128, 256], |s, v| s.uploader_threads = v),
    ];

    let server_runtime = tokio::runtime::Runtime::new().unwrap();
    let server = server_runtime.block_on(start_server_with_delay(&[201], Duration::from_millis(40)));

    println!("Server delay 40 ms per request. Memory fixed at 512 MB. BASE = {}", describe(BASE));
    for (name, _, values, _) in TRIED {
        println!("  {name}: {values:?}");
    }

    for &bandwidth in BANDWIDTHS_MBPS {
        for (name, directory) in FOLDERS {
            println!("\n=== {bandwidth} Mbps limit, {name} ===");
            println!("{:28} {:>8} {:>8} {:>8}", "setting", "secs", "Mbps", "of limit");
            let mut all = vec![("BASE".to_string(), BASE)];
            for (tunable, _, values, apply) in TRIED {
                for &value in *values {
                    let mut settings = BASE;
                    apply(&mut settings, value);
                    all.push((format!("{tunable}={value}"), settings));
                }
            }
            for (label, settings) in all {
                match run_once(config(settings, directory, server.url, bandwidth)) {
                    Ok(run) => {
                        let mbps = run.bytes as f64 * 8.0 / 1e6 / run.secs;
                        println!("{label:28} {:>8.1} {:>8.1} {:>7.0}%", run.secs, mbps, mbps / bandwidth as f64 * 100.0);
                    }
                    Err(e) => println!("{label:28} ERROR: {e}"),
                }
            }
        }
    }
}

// The same settings under different bandwidth limits against the real Azure URLs from Config::new().
// This uploads real data, so run it only when you mean to. Failed uploads print the request URL,
// so don't share the raw output.
//
//   cargo test --release -- --ignored --nocapture real_bandwidth
#[test]
#[ignore]
fn real_bandwidth() {
    const BANDWIDTHS_MBPS: &[u32] = &[8, 20, 50, 100, 200];
    const FOLDERS: &[(&str, &str)] = &[
        ("100MB/1MB (100 files)", "../../test-data/100MB/1MB"),
        ("Mixed/16KB (6,400 small files)", "../../test-data/Mixed/16KB"),
    ];
    const TRIED: &[Tunable] = &[
        ("data_read_size_mb", false, &[1, 2, 8], |s, v| s.data_read_size_mb = v as u64),
        ("uploader_threads", false, &[8, 32, 128, 256], |s, v| s.uploader_threads = v),
    ];

    println!("Real network. Memory fixed at {} MB. BASE = {}", BASE.max_memory_used_mb, describe(BASE));
    for (name, _, values, _) in TRIED {
        println!("  {name}: {values:?}");
    }

    for &bandwidth in BANDWIDTHS_MBPS {
        for (name, directory) in FOLDERS {
            println!("\n=== {bandwidth} Mbps limit, {name} ===");
            println!("{:28} {:>8} {:>8} {:>8}", "setting", "secs", "Mbps", "of limit");
            let mut all = vec![("BASE".to_string(), BASE)];
            for (tunable, _, values, apply) in TRIED {
                for &value in *values {
                    let mut settings = BASE;
                    apply(&mut settings, value);
                    all.push((format!("{tunable}={value}"), settings));
                }
            }
            for (label, settings) in all {
                match run_once(real_config(settings, directory, bandwidth)) {
                    Ok(run) => {
                        let mbps = run.bytes as f64 * 8.0 / 1e6 / run.secs;
                        println!("{label:28} {:>8.1} {:>8.1} {:>7.0}%", run.secs, mbps, mbps / bandwidth as f64 * 100.0);
                    }
                    Err(e) => println!("{label:28} ERROR: {e}"),
                }
            }
        }
    }
}

// The real Azure URLs from Config::new() with the given settings
fn real_config(settings: Settings, directory: &'static str, bandwidth_mbps: u32) -> Arc<Config> {
    let mut config = Config::new();
    config.chunk_read_size_mb = settings.data_read_size_mb;
    config.reader_threads = settings.reader_threads;
    config.reader_to_uploader_channel_limit = settings.reader_channel_limit;
    config.uploader_threads = settings.uploader_threads;
    config.max_memory_used_mb = settings.max_memory_used_mb;
    config.scanner_to_reader_channel_limit = settings.files_channel_limit;
    config.scanner_threads = settings.scanner_threads;
    config.scanner_channel_limit = settings.scanner_channel_limit;
    config.bandwidth_limit_mbps = bandwidth_mbps;
    config.directory = directory;
    Arc::new(config)
}

// Follow-up to real_bandwidth: big files, and repeated runs (median of 3) of the small file rows
// that differed between uploader counts.
//
//   cargo test --release -- --ignored --nocapture real_bandwidth_more
#[test]
#[ignore]
fn real_bandwidth_more() {
    // (title, folder, bandwidths, runs per setting, tunables)
    let parts: Vec<(&str, &'static str, &[u32], usize, &[Tunable])> = vec![
        (
            "100MB/32MB (4 big files)",
            "../../test-data/100MB/32MB",
            &[50, 100, 200],
            1,
            &[
                ("data_read_size_mb", false, &[1, 2, 8, 32], |s, v| s.data_read_size_mb = v as u64),
                ("uploader_threads", false, &[8, 32, 128], |s, v| s.uploader_threads = v),
            ],
        ),
        (
            "Mixed/16KB (6,400 small files)",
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
            println!("{:28} {:>8} {:>8} {:>8}", "setting", "secs", "Mbps", "of limit");
            let mut all = vec![("BASE".to_string(), BASE)];
            for (tunable, _, values, apply) in tried {
                for &value in *values {
                    let mut settings = BASE;
                    apply(&mut settings, value);
                    all.push((format!("{tunable}={value}"), settings));
                }
            }
            for (label, settings) in all {
                let mut times = Vec::new();
                let mut bytes = 0;
                let mut error = None;
                for _ in 0..runs {
                    match run_once(real_config(settings, directory, bandwidth)) {
                        Ok(run) => {
                            times.push(run.secs);
                            bytes = run.bytes;
                        }
                        Err(e) => {
                            error = Some(e);
                            break;
                        }
                    }
                }
                if let Some(e) = error {
                    println!("{label:28} ERROR: {e}");
                    continue;
                }
                let secs = median(times);
                let mbps = bytes as f64 * 8.0 / 1e6 / secs;
                println!("{label:28} {secs:>8.1} {mbps:>8.1} {:>7.0}%", mbps / bandwidth as f64 * 100.0);
            }
        }
    }
}
