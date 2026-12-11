//! Saves benchmark results as rows in `data/bench_results.csv`.

use std::time::{SystemTime, UNIX_EPOCH};

use super::{runner::Measurement, Case, Scenario};
use crate::tests::csv::{append_row, csv_field};

const RESULTS_FILE: &str = "data/bench_results.csv";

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
        ("total_secs", format!("{:.3}", m.total.as_secs_f64())),
        ("mbps", format!("{:.2}", m.mbps())),
        ("files_per_sec", format!("{:.2}", m.files_per_sec())),
        ("error", csv_field(error.unwrap_or(""))),
    ]
}

pub(super) fn save_result(case: &Case, scenario: &Scenario, iteration: usize, m: &Measurement, error: Option<&str>) {
    eprintln!(
        "[BENCH] {} / {} #{iteration} | {} files, {} bytes | total {:.2?} | {:.2} Mbps, {:.1} files/s{}",
        case.name,
        scenario.name,
        m.files,
        m.total_bytes,
        m.total,
        m.mbps(),
        m.files_per_sec(),
        error.map(|e| format!(" | ERROR: {e}")).unwrap_or_default(),
    );

    append_row(RESULTS_FILE, &csv_columns(case, scenario, iteration, m, error));
}
