//! Tunable sweeps: changes one setting at a time, all other settings are the Config::new() values
//! (batch uploads off, except in the batch_size_kb, uploader_threads_batched and current_config sweeps). One CSV row per run.
//!
//!   BENCH_DIR=data/benchmark-results/<name> cargo test --release -- --ignored --nocapture --exact tests::tunables_bench::tunables_bench
//!
//! The sweeps with uploads on send real data to the Azure URLs in Config::new() (about 11 GB with 3 runs).
//! TUNABLES=reader_threads,scanner_threads runs only these sweeps (default: all). SCENARIOS=1KB,2MB and
//! VALUES=1,2,4 run only these scenarios and values (default: all). RUNS=1 changes the runs
//! per value (default 3). Runs go round by round (every value once, then again), so slow drift spreads
//! over all values. Results: BENCH_DIR/runs.csv (default data/benchmark-results/tunables-<unix time>).

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::{
    config::Config,
    tests::{
        csv::append_row,
        file_size_bench::{metrics, run_once},
    },
};

struct Sweep {
    tunable: &'static str,
    uploads: bool,
    // (data folder name, values)
    scenarios: &'static [(&'static str, &'static [u64])],
}

const SWEEPS: &[Sweep] = &[
    // 1KB starts at 8: with 1-4 threads one run takes up to about an hour (35 ms per request)
    Sweep { tunable: "uploader_threads", uploads: true, scenarios: &[
        ("1KB", &[8, 16, 32, 64, 128, 256]),
        ("16KB", &[2, 4, 8, 16, 32, 64, 128, 256]),
        ("2MB", &[1, 2, 4, 8, 16, 32, 64, 128, 256]),
        ("32MB", &[1, 2, 4, 8, 16, 32, 64, 128, 256]),
    ] },
    Sweep { tunable: "chunk_read_size_kb", uploads: true, scenarios: &[("32MB", &[1, 4, 16, 64, 128, 256, 512, 1024, 2048, 4096, 8192])] },
    // 0 = batch uploads off
    Sweep { tunable: "batch_size_kb", uploads: true, scenarios: &[
        ("1KB", &[0, 1, 4, 16, 64, 128, 512, 1024, 2048, 4096]),
        ("16KB", &[0, 1, 4, 16, 64, 128, 512, 1024, 2048, 4096]),
    ] },
    Sweep { tunable: "bandwidth_limit_mbps", uploads: true, scenarios: &[("32MB", &[10, 25, 50, 75, 100])] },
    Sweep { tunable: "reader_threads", uploads: false, scenarios: &[
        ("1KB", &[1, 2, 4, 8, 16, 32, 64, 128, 256]),
        ("32MB", &[1, 2, 4, 8, 16, 32, 64, 128, 256]),
    ] },
    Sweep { tunable: "scanner_threads", uploads: false, scenarios: &[("Dirs", &[1, 2, 4, 8, 16, 32, 64])] },
    Sweep { tunable: "reader_to_uploader_channel_limit", uploads: true, scenarios: &[("1KB", &[1, 4, 16, 64, 256, 1024])] },
    Sweep { tunable: "scanner_to_reader_channel_limit", uploads: false, scenarios: &[("1KB", &[1, 4, 16, 64, 256, 1024])] },
    // Uploader threads with batch uploads on (batch_size_kb from Config::new())
    Sweep { tunable: "uploader_threads_batched", uploads: true, scenarios: &[
        ("1KB", &[1, 2, 4, 8, 16, 32, 64, 128]),
        ("16KB", &[1, 2, 4, 8, 16, 32, 64, 128]),
    ] },
    // Config::new() as it is, batching included (value is not used)
    Sweep { tunable: "current_config", uploads: true, scenarios: &[("512B", &[0]), ("1KB", &[0]), ("4KB", &[0]), ("16KB", &[0])] },
];

fn config(sweep: &Sweep, scenario: &str, value: u64) -> Arc<Config> {
    let mut config = Config::new();
    config.directory = leak(format!("../../test-data/100MB/{scenario}"));
    config.upload_enabled = sweep.uploads;
    config.batch_uploads = false;
    match sweep.tunable {
        "uploader_threads" => config.uploader_threads = value as usize,
        "chunk_read_size_kb" => config.chunk_read_size_kb = value,
        "batch_size_kb" => {
            config.batch_uploads = value > 0;
            config.batch_size_kb = value;
        }
        "bandwidth_limit_mbps" => config.bandwidth_limit_mbps = value as u32,
        "reader_threads" => config.reader_threads = value as usize,
        "scanner_threads" => config.scanner_threads = value as usize,
        "reader_to_uploader_channel_limit" => config.reader_to_uploader_channel_limit = value as usize,
        "scanner_to_reader_channel_limit" => config.scanner_to_reader_channel_limit = value as usize,
        "uploader_threads_batched" => {
            config.batch_uploads = true;
            config.uploader_threads = value as usize;
        }
        "current_config" => config.batch_uploads = Config::new().batch_uploads,
        other => panic!("unknown tunable {other}"),
    }
    Arc::new(config)
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

#[test]
#[ignore]
fn tunables_bench() {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let dir = std::env::var("BENCH_DIR").unwrap_or(format!("data/benchmark-results/tunables-{now}"));
    let path = format!("{dir}/runs.csv");
    assert!(!std::path::Path::new(&path).exists(), "{path} already exists");
    let runs: usize = std::env::var("RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let only = std::env::var("TUNABLES").unwrap_or_default();
    let only_scenarios = std::env::var("SCENARIOS").unwrap_or_default();
    let only_values = std::env::var("VALUES").unwrap_or_default();
    println!("Results: {path}");

    for sweep in SWEEPS {
        if !only.is_empty() && !only.split(',').any(|t| t == sweep.tunable) {
            continue;
        }
        for run in 1..=runs {
            for &(scenario, values) in sweep.scenarios {
                if !only_scenarios.is_empty() && !only_scenarios.split(',').any(|s| s == scenario) {
                    continue;
                }
                for &value in values {
                    if !only_values.is_empty() && !only_values.split(',').any(|v| v == value.to_string()) {
                        continue;
                    }
                    let config = config(sweep, scenario, value);
                    let result = run_once(Arc::clone(&config), Duration::from_secs(3 * 3600));
                    let (status, error, numbers) = match &result {
                        Ok((stats, secs)) => ("ok", String::new(), metrics(stats, *secs)),
                        Err(e) => ("error", e.clone(), Vec::new()),
                    };
                    let total = numbers.iter().find(|(name, _)| *name == "total_s").map_or(0.0, |(_, v)| *v);
                    println!("{} = {value:<8} {scenario:<5} run {run}/{runs}: {status} {total:.2}s {error}", sweep.tunable);

                    let mut row = vec![
                        ("tunable", sweep.tunable.to_string()),
                        ("value", value.to_string()),
                        ("scenario", scenario.to_string()),
                        ("uploads", sweep.uploads.to_string()),
                        ("run", run.to_string()),
                        ("status", status.to_string()),
                        ("error", crate::tests::csv::csv_field(&error)),
                        ("scanner_threads", config.scanner_threads.to_string()),
                        ("scanner_channel_limit", config.scanner_channel_limit.to_string()),
                        ("scanner_to_reader_channel_limit", config.scanner_to_reader_channel_limit.to_string()),
                        ("chunk_read_size_kb", config.chunk_read_size_kb.to_string()),
                        ("reader_threads", config.reader_threads.to_string()),
                        ("reader_to_uploader_channel_limit", config.reader_to_uploader_channel_limit.to_string()),
                        ("uploader_threads", config.uploader_threads.to_string()),
                        ("batch_size_kb", if config.batch_uploads { config.batch_size_kb } else { 0 }.to_string()),
                        ("max_memory_used_mb", config.max_memory_used_mb.to_string()),
                        ("bandwidth_limit_mbps", config.bandwidth_limit_mbps.to_string()),
                    ];
                    // An error row keeps the same columns, with empty numbers
                    let names = metrics(&crate::stats::Stats::default(), 0.0);
                    for (i, (name, _)) in names.iter().enumerate() {
                        row.push((name, numbers.get(i).map_or(String::new(), |(_, v)| format!("{v:.6}"))));
                    }
                    append_row(&path, &row);
                }
            }
        }
    }
}
