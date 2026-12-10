//! Saves benchmark results as rows in `data/bench_results.csv`.

use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use super::{runner::Measurement, Case, Scenario};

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
