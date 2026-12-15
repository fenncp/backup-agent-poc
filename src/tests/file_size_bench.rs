//! File size benchmarks on the 100MB folders, same settings for every run.
//!
//! file_size_bench: reader only (upload_enabled = false). Runs: first_run (1), warm_cache_runs (5),
//! warm_cache_validation (5) and reader_only (5).
//! upload_size_bench: real upload to the Azure URLs in Config::new(), no bandwidth limit.
//! Runs: first_run (1) and repeat_runs (3). Uploads about 400 MB per file size.
//!
//!   BENCH_DIR=data/benchmark-results/<name> cargo test --release -- --ignored --nocapture file_size_bench
//!   BENCH_DIR=data/benchmark-results/<name> cargo test --release -- --ignored --nocapture upload_size_bench
//!
//! Add SIZES=16KB,1KB,512B to run only some sizes, CHUNK_KB=512 to change the chunk size (default 2048),
//! RUNS=1 to do only that many runs (upload_size_bench) and BATCH_KB=512 to turn on batch uploads.
//!
//! Results go to BENCH_DIR (default data/benchmark-results/<unix time>): one folder per file size with
//! one CSV per condition, and summary CSVs at the top. Nothing is overwritten.

use std::{
    sync::{atomic::{AtomicU64, Ordering}, Arc},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{config::Config, run_backup, stats::Stats, tests::csv::append_row};

// (name, folder, size of one file in bytes)
const DATASETS: &[(&str, &str, u64)] = &[
    ("32MB", "../../test-data/100MB/32MB", 32 << 20),
    ("8MB", "../../test-data/100MB/8MB", 8 << 20),
    ("2MB", "../../test-data/100MB/2MB", 2 << 20),
    ("1MB", "../../test-data/100MB/1MB", 1 << 20),
    ("512KB", "../../test-data/100MB/512KB", 512 << 10),
    ("128KB", "../../test-data/100MB/128KB", 128 << 10),
    ("64KB", "../../test-data/100MB/64KB", 64 << 10),
    ("16KB", "../../test-data/100MB/16KB", 16 << 10),
    ("4KB", "../../test-data/100MB/4KB", 4 << 10),
    ("1KB", "../../test-data/100MB/1KB", 1 << 10),
    ("512B", "../../test-data/100MB/512B", 512),
];

// (condition, runs)
const READER_CONDITIONS: &[(&str, usize)] = &[("first_run", 1), ("warm_cache_runs", 5), ("warm_cache_validation", 5), ("reader_only", 5)];
const UPLOAD_CONDITIONS: &[(&str, usize)] = &[("first_run", 1), ("repeat_runs", 3)];

fn config(directory: &'static str, upload_enabled: bool, bandwidth_limit_mbps: u32) -> Arc<Config> {
    let mut config = Config::new();
    config.reader_threads = 64;
    config.scanner_threads = 16;
    config.scanner_channel_limit = 8;
    config.scanner_to_reader_channel_limit = 256;
    // CHUNK_KB=512 changes the chunk size (default 2048)
    config.chunk_read_size_kb = std::env::var("CHUNK_KB").ok().and_then(|v| v.parse().ok()).unwrap_or(2048);
    config.reader_to_uploader_channel_limit = 16;
    config.uploader_threads = 64;
    config.bandwidth_limit_mbps = bandwidth_limit_mbps;
    config.upload_enabled = upload_enabled;
    // BATCH_KB=512 turns on batch uploads with that batch size (default off)
    if let Some(kb) = std::env::var("BATCH_KB").ok().and_then(|v| v.parse().ok()) {
        config.batch_uploads = true;
        config.batch_size_kb = kb;
    }
    config.directory = directory;
    Arc::new(config)
}

// One run's numbers, in CSV column order
pub(super) fn metrics(stats: &Stats, total_secs: f64) -> Vec<(&'static str, f64)> {
    let (scanner, reader, uploader) = (&stats.scanner, &stats.reader, &stats.uploader);
    let n = |c: &AtomicU64| c.load(Ordering::Relaxed) as f64;
    let s = |c: &AtomicU64| c.load(Ordering::Relaxed) as f64 / 1e9;
    let div = |a: f64, b: f64| if b > 0.0 { a / b } else { 0.0 };
    let mb = |bytes: f64| bytes / (1024.0 * 1024.0);

    let bytes = n(&reader.total_bytes_read);
    let reads = n(&reader.total_chunks_read);
    let read_s = s(&reader.read_time_ns);
    let reader_active = reader.timer.elapsed().as_secs_f64();
    let uploader_active = uploader.timer.elapsed().as_secs_f64();
    let uploaded = n(&uploader.total_bytes_uploaded);
    vec![
        ("files_read", n(&reader.completed_files)),
        ("files_failed", n(&reader.failed_files)),
        ("bytes_read", bytes),
        ("read_ops", reads),
        ("open_time_s", s(&reader.open_time_ns)),
        ("metadata_time_s", s(&reader.metadata_time_ns)),
        ("data_read_time_s", read_s),
        ("avg_read_latency_ms", div(read_s, reads) * 1000.0),
        // Per reader: data / summed read-call time. Not the whole stage
        ("per_reader_throughput_mb_s", div(mb(bytes), read_s)),
        ("per_reader_iops", div(reads, read_s)),
        ("reader_active_s", reader_active),
        // Whole stage: data / reader active (wall-clock) time
        ("reader_stage_throughput_mb_s", div(mb(bytes), reader_active)),
        ("reader_thread_wait_s", s(&reader.waiting_reader_slot_ns)),
        ("memory_wait_s", s(&reader.memory_wait_ns)),
        ("channel_send_wait_s", s(&reader.channel_send_wait_ns)),
        ("scanner_active_s", scanner.timer.elapsed().as_secs_f64()),
        ("uploader_active_s", uploader_active),
        ("total_s", total_secs),
        ("pipeline_throughput_mb_s", div(mb(uploaded), total_secs)),
        // Uploaded data / uploader active (wall-clock) time. With uploads off this is not network speed
        ("upload_throughput_mbps", div(uploaded * 8.0 / 1e6, uploader_active)),
        // Uploaded data / whole run time
        ("end_to_end_mbps", div(uploaded * 8.0 / 1e6, total_secs)),
        ("files_uploaded", n(&uploader.uploaded_files)),
        ("requests", n(&uploader.requests)),
        ("request_time_s", s(&uploader.total_network_call_time_ns)),
        ("avg_request_ms", div(s(&uploader.total_network_call_time_ns), n(&uploader.requests)) * 1000.0),
        ("upload_thread_wait_s", s(&uploader.waiting_upload_slot_ns)),
        ("bandwidth_limit_wait_s", s(&uploader.limiter_wait_ns)),
        ("failed_chunks", n(&uploader.failed_uploads)),
    ]
}

pub(super) fn run_once(config: Arc<Config>, timeout: Duration) -> Result<(Stats, f64), String> {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let stats = Stats::default();
    let start = Instant::now();
    let result = runtime.block_on(async { tokio::time::timeout(timeout, run_backup(config, stats.clone())).await });
    let secs = start.elapsed().as_secs_f64();
    runtime.shutdown_background();
    match result {
        Err(_) => Err(format!("timed out after {timeout:?}")),
        Ok(Err(e)) => Err(e.to_string()),
        Ok(Ok(())) => Ok((stats, secs)),
    }
}

fn median_min_max(mut values: Vec<f64>) -> (f64, f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mid = values.len() / 2;
    let median = if values.len() % 2 == 0 { (values[mid - 1] + values[mid]) / 2.0 } else { values[mid] };
    (median, values[0], values[values.len() - 1])
}

#[test]
#[ignore]
fn file_size_bench() {
    run_bench(READER_CONDITIONS, false, 100, Duration::from_secs(600));
}

#[test]
#[ignore]
fn upload_size_bench() {
    // RUNS=1 does only that many repeat runs, no first run (for alternating runs from a script)
    let runs = std::env::var("RUNS").ok().and_then(|v| v.parse().ok());
    let conditions = match runs {
        Some(n) => vec![("repeat_runs", n)],
        None => UPLOAD_CONDITIONS.to_vec(),
    };
    run_bench(&conditions, true, 100_000, Duration::from_secs(3600));
}

fn run_bench(conditions: &[(&str, usize)], upload_enabled: bool, bandwidth_limit_mbps: u32, timeout: Duration) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let dir = std::env::var("BENCH_DIR").unwrap_or(format!("data/benchmark-results/{now}"));
    assert!(!std::path::Path::new(&format!("{dir}/summary.csv")).exists(), "{dir} already has results");
    let base = config("", upload_enabled, bandwidth_limit_mbps);
    println!(
        "Results: {dir}\nSettings: reader_threads {}, scanner_threads {}, scanner_channel_limit {}, scanner_to_reader_channel_limit {}, \
         chunk_read_size_kb {}, reader_to_uploader_channel_limit {}, uploader_threads {}, bandwidth_limit_mbps {}, max_memory_used_mb {}, upload_enabled {}",
        base.reader_threads, base.scanner_threads, base.scanner_channel_limit, base.scanner_to_reader_channel_limit, base.chunk_read_size_kb,
        base.reader_to_uploader_channel_limit, base.uploader_threads, base.bandwidth_limit_mbps, base.max_memory_used_mb, base.upload_enabled
    );

    // SIZES=16KB,1KB runs only these sizes (default: all)
    let sizes = std::env::var("SIZES").unwrap_or_default();
    for &(name, folder, file_size) in DATASETS {
        if !sizes.is_empty() && !sizes.split(',').any(|s| s == name) {
            continue;
        }
        if !std::path::Path::new(folder).is_dir() {
            println!("\n{name}: {folder} not found, skipped");
            continue;
        }
        for &(condition, runs) in conditions {
            // metric name -> values of the successful runs
            let mut values: Vec<(&str, Vec<f64>)> = Vec::new();
            let mut failed_runs = 0;
            for run in 1..=runs {
                let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
                println!("\n##### {name} {condition} run {run}/{runs} #####");
                let config = config(folder, upload_enabled, bandwidth_limit_mbps);
                let mut row = vec![
                    ("timestamp", timestamp.to_string()),
                    ("dataset", name.to_string()),
                    ("file_size_bytes", file_size.to_string()),
                    ("condition", condition.to_string()),
                    ("run", run.to_string()),
                    ("reader_threads", config.reader_threads.to_string()),
                    ("scanner_threads", config.scanner_threads.to_string()),
                    ("chunk_read_size_kb", config.chunk_read_size_kb.to_string()),
                    // 0 = batch uploads off
                    ("batch_size_kb", if config.batch_uploads { config.batch_size_kb } else { 0 }.to_string()),
                    ("uploader_threads", config.uploader_threads.to_string()),
                    ("max_memory_used_mb", config.max_memory_used_mb.to_string()),
                    ("upload_enabled", config.upload_enabled.to_string()),
                    ("bandwidth_limit_mbps", config.bandwidth_limit_mbps.to_string()),
                ];
                match run_once(config, timeout) {
                    Ok((stats, secs)) => {
                        stats.print(folder);
                        row.push(("status", "ok".to_string()));
                        row.push(("error", String::new()));
                        for (metric, value) in metrics(&stats, secs) {
                            row.push((metric, format!("{value:.6}")));
                            match values.iter_mut().find(|(m, _)| *m == metric) {
                                Some((_, list)) => list.push(value),
                                None => values.push((metric, vec![value])),
                            }
                        }
                    }
                    Err(e) => {
                        println!("RUN FAILED: {e}");
                        failed_runs += 1;
                        row.push(("status", "error".to_string()));
                        row.push(("error", e.replace(',', ";")));
                        for (metric, _) in metrics(&Stats::default(), 0.0) {
                            row.push((metric, String::new()));
                        }
                    }
                }
                append_row(&format!("{dir}/{name}/{condition}.csv"), &row);
            }

            // One summary row per dataset and condition: median, min and max of every metric
            let mut summary = vec![
                ("dataset", name.to_string()),
                ("file_size_bytes", file_size.to_string()),
                ("condition", condition.to_string()),
                ("runs", runs.to_string()),
                ("failed_runs", failed_runs.to_string()),
            ];
            let stat = |metric: &str| median_min_max(values.iter().find(|(m, _)| *m == metric).map(|(_, v)| v.clone()).unwrap_or_default());
            for (metric, _) in metrics(&Stats::default(), 0.0) {
                let (median, min, max) = stat(metric);
                summary.push((leak_name(format!("{metric}_median")), format!("{median:.6}")));
                summary.push((leak_name(format!("{metric}_min")), format!("{min:.6}")));
                summary.push((leak_name(format!("{metric}_max")), format!("{max:.6}")));
            }
            append_row(&format!("{dir}/summary.csv"), &summary);

            // File size vs one metric, for graphs
            let base_row = |metric: &str, unit: &str| {
                let (median, min, max) = stat(metric);
                vec![
                    ("dataset", name.to_string()),
                    ("file_size_bytes", file_size.to_string()),
                    ("condition", condition.to_string()),
                    ("metric", format!("{metric} ({unit})")),
                    ("median", format!("{median:.6}")),
                    ("min", format!("{min:.6}")),
                    ("max", format!("{max:.6}")),
                ]
            };
            append_row(&format!("{dir}/reader_throughput.csv"), &base_row("per_reader_throughput_mb_s", "MB/s"));
            append_row(&format!("{dir}/reader_iops.csv"), &base_row("per_reader_iops", "reads/s"));
            append_row(&format!("{dir}/read_latency.csv"), &base_row("avg_read_latency_ms", "ms"));
            append_row(&format!("{dir}/pipeline_throughput.csv"), &base_row("pipeline_throughput_mb_s", "MB/s"));
            if upload_enabled {
                append_row(&format!("{dir}/upload_throughput.csv"), &base_row("upload_throughput_mbps", "Mbps"));
                append_row(&format!("{dir}/end_to_end_throughput.csv"), &base_row("end_to_end_mbps", "Mbps"));
                append_row(&format!("{dir}/request_latency.csv"), &base_row("avg_request_ms", "ms"));
            }
        }
    }
}

// Column names are &'static str in append_row
fn leak_name(name: String) -> &'static str {
    Box::leak(name.into_boxed_str())
}
