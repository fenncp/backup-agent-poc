//! Adds rows to a results CSV file.

use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Adds one row as (column, value) pairs, so the header and the values can't get out of step.
/// The file is created with a header. A file with a different header (older columns) is renamed
/// aside (`name.old-<time>.csv`), so the layouts don't mix.
pub fn append_row(path: &str, columns: &[(&str, String)]) {
    let header: Vec<&str> = columns.iter().map(|(name, _)| *name).collect();
    let values: Vec<&str> = columns.iter().map(|(_, value)| value.as_str()).collect();
    let mut file = open_results_file(path, &header.join(","));
    writeln!(file, "{}", values.join(",")).expect("failed to write result");
}

fn open_results_file(path: &str, header: &str) -> File {
    let path = Path::new(path);
    fs::create_dir_all(path.parent().unwrap()).expect("failed to create data directory");

    if path.exists() {
        let existing_header = File::open(path)
            .ok()
            .and_then(|f| BufReader::new(f).lines().next())
            .and_then(|line| line.ok());

        if existing_header.as_deref() != Some(header) {
            let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
            fs::rename(path, path.with_extension(format!("old-{timestamp}.csv"))).expect("failed to rename old results file");
        }
    }

    let mut file = OpenOptions::new().create(true).append(true).open(path).expect("failed to open results file");
    if file.metadata().map(|m| m.len() == 0).unwrap_or(true) {
        writeln!(file, "{header}").expect("failed to write CSV header");
    }
    file
}

/// Quotes a CSV value if it has a comma, quote or newline.
pub fn csv_field(value: &str) -> String {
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
