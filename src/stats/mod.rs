// Run statistics: one file per pipeline stage, plus the stage timer and shared helpers
pub(crate) mod common;
mod reader;
mod scanner;
mod timer;
mod uploader;

pub use reader::ReaderStats;
pub use scanner::ScannerStats;
pub use timer::StageTimer;
pub use uploader::UploaderStats;

use common::mib;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[derive(Default, Clone)]
pub struct Stats {
    pub scanner: Arc<ScannerStats>,
    pub reader: Arc<ReaderStats>,
    pub uploader: Arc<UploaderStats>,
}

impl Stats {
    // Short summary: total time, read time, upload time per request and read to sent
    pub fn print_brief(&self, total: Duration) {
        println!("Total Time:                {total:?}");
        self.reader.print_brief();
        self.uploader.print_brief();
    }

    pub fn print(&self, directory: &str) {
        self.scanner.print(directory);
        self.reader.print();
        self.uploader.print();
        self.print_time_per_file();
    }

    // The per file work and wait times of the reader and uploader, the same numbers as in their stats.
    // Times are added over parallel threads, so they can add up to more than a file really took.
    // The scanner is not here: its work is per directory, so a per file time would mislead
    fn print_time_per_file(&self) {
        let (read, read_wait) = self.reader.per_file();
        let (upload, upload_wait) = self.uploader.per_file();
        let rows = [
            ("Reader: read time", read),
            ("Reader: waits", read_wait),
            ("Uploader: network calls", upload),
            ("Uploader: waits", upload_wait),
        ];
        let total: f64 = rows.iter().map(|(_, time)| time).sum();

        println!("============= TIME PER FILE (average) =============");
        for (name, time) in rows {
            let share = if total > 0.0 { time / total * 100.0 } else { 0.0 };
            println!("{name:<38}{:>10.1} ms {share:>5.1}%", time * 1000.0);
        }
        println!("{:<38}{:>10.1} ms", "Total", total * 1000.0);
        println!("===================================================\n");
    }

    // Prints a 5 line table. When `redraw` is true it first moves up over the previous one
    pub fn print_progress(&self, redraw: bool) {
        let load = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        let per_second = |count: u64, elapsed: Duration| count as f64 / elapsed.as_secs_f64().max(0.001);
        let scan_finished = self.scanner.timer.is_finished();
        let scan_time = self.scanner.timer.elapsed();
        let read_time = self.reader.timer.elapsed();
        let upload_time = self.uploader.timer.elapsed();

        let scanned_files = load(&self.scanner.total_files);
        let scanned_bytes = load(&self.scanner.total_bytes);
        let read_files = load(&self.reader.completed_files);
        let read_chunks = load(&self.reader.total_chunks_read);
        let uploaded_files = load(&self.uploader.uploaded_files);
        let uploaded_chunks = load(&self.uploader.total_upload_chunks);
        let uploaded_bytes = load(&self.uploader.total_bytes_uploaded);

        let time_left = if self.uploader.timer.is_finished() {
            "done".to_string()
        } else if !scan_finished || uploaded_bytes == 0 {
            "calculating...".to_string()
        } else {
            let bytes_per_second = uploaded_bytes as f64 / upload_time.as_secs_f64();
            let seconds = scanned_bytes.saturating_sub(uploaded_bytes) as f64 / bytes_per_second;
            format_duration(seconds as u64)
        };

        if redraw {
            print!("\x1b[5A");
        }
        println!("\x1b[K{:<10}{:>8}{:>9}{:>9}{:>11}{:>10}{:>8}", "Progress", "Files", "Chunks", "MB", "Files/min", "Chunks/s", "Failed");
        println!(
            "\x1b[K{:<10}{:>8}{:>9}{:>9.0}{:>11.1}{:>10}{:>8}",
            if scan_finished { "Scanned" } else { "Scanning" },
            scanned_files,
            "-",
            mib(scanned_bytes),
            per_second(scanned_files, scan_time) * 60.0,
            "-",
            "-",
        );
        println!(
            "\x1b[K{:<10}{:>8}{:>9}{:>9.0}{:>11.1}{:>10.1}{:>8}",
            "Read",
            read_files,
            read_chunks,
            mib(load(&self.reader.total_bytes_read)),
            per_second(read_files, read_time) * 60.0,
            per_second(read_chunks, read_time),
            load(&self.reader.failed_files),
        );
        println!(
            "\x1b[K{:<10}{:>8}{:>9}{:>9.0}{:>11.1}{:>10.1}{:>8}",
            "Uploaded",
            uploaded_files,
            uploaded_chunks,
            mib(uploaded_bytes),
            per_second(uploaded_files, upload_time) * 60.0,
            per_second(uploaded_chunks, upload_time),
            load(&self.uploader.failed_uploads),
        );
        println!("\x1b[KTime left: {time_left}");
    }
}

fn format_duration(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, seconds % 3600 / 60),
    }
}
