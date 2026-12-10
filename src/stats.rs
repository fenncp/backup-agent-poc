use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Stats {
    pub scanner: Arc<ScannerStats>,
    pub reader: Arc<ReaderStats>,
    pub uploader: Arc<UploaderStats>,
}

impl Stats {
    pub fn print(&self, scanner_threads: usize) {
        self.scanner.print(scanner_threads);
        self.reader.print();
        self.uploader.print();
        self.print_time_per_file();
    }

    // Splits the average time spent on one file between the scanner, reader and uploader
    fn print_time_per_file(&self) {
        let per_file = |total_ns: &AtomicU64, files: &AtomicU64| {
            let files = count(files);
            if files > 0 { secs(total_ns) / files as f64 } else { 0.0 }
        };
        let scan = per_file(&self.scanner.scan_work_ns, &self.scanner.total_files);
        // Failed files took time too, so divide by every file the stage worked on
        let read_files = count(&self.reader.completed_files) + count(&self.reader.failed_files);
        let read = per(secs(&self.reader.total_read_time_ns), read_files);
        // Every file read in full was handed to the uploader, whether its uploads worked or not
        let upload = per_file(&self.uploader.total_network_call_time_ns, &self.reader.completed_files);
        let total = scan + read + upload;
        let share = |t: f64| if total > 0.0 { t / total * 100.0 } else { 0.0 };

        println!("================ TIME PER FILE (average) ==========");
        println!("Scanner (reading directories):       {:>9.3} ms  {:>5.1}%", scan * 1000.0, share(scan));
        println!("Reader (reading file data):          {:>9.3} ms  {:>5.1}%", read * 1000.0, share(read));
        println!("Uploader (network calls):            {:>9.3} ms  {:>5.1}%", upload * 1000.0, share(upload));
        println!("Total:                               {:>9.3} ms", total * 1000.0);
        println!("Waiting (queues, memory, bandwidth limit) is not counted");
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
        println!("\x1b[K{:<10}{:>8}{:>9}{:>9}{:>9}{:>10}{:>8}", "Progress", "Files", "Chunks", "MB", "Files/s", "Chunks/s", "Failed");
        println!(
            "\x1b[K{:<10}{:>8}{:>9}{:>9.0}{:>9.1}{:>10}{:>8}",
            if scan_finished { "Scanned" } else { "Scanning" },
            scanned_files,
            "-",
            mib(scanned_bytes),
            per_second(scanned_files, scan_time),
            "-",
            "-",
        );
        println!(
            "\x1b[K{:<10}{:>8}{:>9}{:>9.0}{:>9.1}{:>10.1}{:>8}",
            "Read",
            read_files,
            read_chunks,
            mib(load(&self.reader.total_bytes_read)),
            per_second(read_files, read_time),
            per_second(read_chunks, read_time),
            load(&self.reader.failed_files),
        );
        println!(
            "\x1b[K{:<10}{:>8}{:>9}{:>9.0}{:>9.1}{:>10.1}{:>8}",
            "Uploaded",
            uploaded_files,
            uploaded_chunks,
            mib(uploaded_bytes),
            per_second(uploaded_files, upload_time),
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

#[derive(Default)]
pub struct ScannerStats {
    pub directories_found: AtomicU64,
    pub total_files: AtomicU64,
    pub total_bytes: AtomicU64,
    pub timer: StageTimer,
    // Time the scan threads spent reading directories, without waiting to send
    pub scan_work_ns: AtomicU64,
    // The loop in scan_files (single task, so real time)
    pub free_thread_wait_ns: AtomicU64,
    pub free_thread_waits: AtomicU64,
    // Added over all scan threads
    pub directory_send_wait_ns: AtomicU64,
    pub directory_send_waits: AtomicU64,
    pub files_send_wait_ns: AtomicU64,
    pub files_send_waits: AtomicU64,
}

// When a stage was active: from its first work until it finished (or until now)
#[derive(Default)]
pub struct StageTimer {
    started: OnceLock<Instant>,
    finished: OnceLock<Instant>,
}

impl StageTimer {
    pub fn start(&self) {
        if self.started.get().is_none() {
            let _ = self.started.set(Instant::now());
        }
    }

    pub fn finish(&self) {
        let _ = self.finished.set(Instant::now());
    }

    pub fn is_finished(&self) -> bool {
        self.finished.get().is_some()
    }

    pub fn elapsed(&self) -> Duration {
        let Some(started) = self.started.get() else { return Duration::ZERO };
        let end = self.finished.get().copied().unwrap_or_else(Instant::now);
        end.duration_since(*started)
    }
}

fn add(counter: &AtomicU64, d: Duration) {
    counter.fetch_add(d.as_nanos() as u64, Ordering::Relaxed);
}

fn add_wait(time: &AtomicU64, count: &AtomicU64, wait: Option<Duration>) {
    if let Some(d) = wait {
        count.fetch_add(1, Ordering::Relaxed);
        add(time, d);
    }
}

fn count(counter: &AtomicU64) -> u64 {
    counter.load(Ordering::Relaxed)
}

fn secs(counter: &AtomicU64) -> f64 {
    counter.load(Ordering::Relaxed) as f64 / 1e9
}

impl ScannerStats {
    pub fn record_scan_work(&self, work: Duration) {
        add(&self.scan_work_ns, work);
    }

    pub fn record_directory_found(&self) {
        self.directories_found.fetch_add(1, Ordering::Relaxed);
    }

    // Directories were waiting because every scan thread was busy. A wait can span several loop
    // passes (a new directory can arrive meanwhile), so it is counted once, when a thread frees up
    pub fn record_free_thread_wait(&self, wait: Duration, thread_freed: bool) {
        add(&self.free_thread_wait_ns, wait);
        if thread_freed {
            self.free_thread_waits.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn record_directory_send_wait(&self, wait: Option<Duration>) {
        add_wait(&self.directory_send_wait_ns, &self.directory_send_waits, wait);
    }

    // Counts the file as found once it has been sent to the readers
    pub fn record_file_sent(&self, bytes: u64, wait: Option<Duration>) {
        self.total_files.fetch_add(1, Ordering::Relaxed);
        self.total_bytes.fetch_add(bytes, Ordering::Relaxed);
        add_wait(&self.files_send_wait_ns, &self.files_send_waits, wait);
    }

    pub fn print(&self, scan_threads: usize) {
        let total = self.timer.elapsed().as_secs_f64();
        let pct = |t: f64| if total > 0.0 { t / total * 100.0 } else { 0.0 };
        let per_thread = |counter: &AtomicU64| secs(counter) / scan_threads.max(1) as f64;

        let files = count(&self.total_files);
        let free_thread_wait = secs(&self.free_thread_wait_ns);
        let directory_send_wait = per_thread(&self.directory_send_wait_ns);
        let files_send_wait = per_thread(&self.files_send_wait_ns);

        println!("\n================== SCANNER STATS ==================");
        println!("Directories found:                    {}", count(&self.directories_found));
        println!("Files found:                          {files}");
        println!("Files/sec:                            {:.2}", if total > 0.0 { files as f64 / total } else { 0.0 });

        println!("\nMain loop:");
        println!("  Waiting for a free thread:          {free_thread_wait:.2}s ({:.0}%, {} times)", pct(free_thread_wait), count(&self.free_thread_waits));

        println!("\nScan threads (average per thread):");
        println!("  Waiting to send directories:        {directory_send_wait:.2}s ({:.0}%, {} times)", pct(directory_send_wait), count(&self.directory_send_waits));
        println!("  Waiting to send files:              {files_send_wait:.2}s ({:.0}%, {} times)  (readers too slow)", pct(files_send_wait), count(&self.files_send_waits));

        println!("\nActive time:                          {total:.2}s");
        println!("===================================================\n");
    }
}

#[derive(Default)]
pub struct ReaderStats {
    pub timer: StageTimer,
    pub completed_files: AtomicU64,
    pub failed_files: AtomicU64,
    pub total_bytes_read: AtomicU64,
    pub total_chunks_read: AtomicU64,
    // Added over all readers running in parallel
    pub total_read_time_ns: AtomicU64,
    pub channel_send_wait_ns: AtomicU64,
    pub memory_wait_ns: AtomicU64,
    // File spawner (single task, so real time)
    pub waiting_reader_slot_ns: AtomicU64,
    // How many times a wait actually happened (not free right away)
    pub reader_slot_waits: AtomicU64,
    pub memory_waits: AtomicU64,
    pub channel_send_waits: AtomicU64,
    // Waiting for the scanner to send a file (single task, so real time)
    pub files_recv_wait_ns: AtomicU64,
    pub files_recv_waits: AtomicU64,
}

impl ReaderStats {
    pub fn record_file_completed(&self) {
        self.completed_files.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_file_failed(&self) {
        self.failed_files.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_read(&self, bytes: usize, duration: Duration) {
        self.timer.start();
        self.total_bytes_read.fetch_add(bytes as u64, Ordering::Relaxed);
        self.total_chunks_read.fetch_add(1, Ordering::Relaxed);
        add(&self.total_read_time_ns, duration);
    }

    // The record_*_wait functions take None when there was no wait
    pub fn record_waiting_reader_slot(&self, wait: Option<Duration>) {
        add_wait(&self.waiting_reader_slot_ns, &self.reader_slot_waits, wait);
    }

    pub fn record_memory_wait(&self, wait: Option<Duration>) {
        add_wait(&self.memory_wait_ns, &self.memory_waits, wait);
    }

    pub fn record_files_recv_wait(&self, wait: Option<Duration>) {
        add_wait(&self.files_recv_wait_ns, &self.files_recv_waits, wait);
    }

    pub fn record_channel_send_wait(&self, wait: Option<Duration>) {
        add_wait(&self.channel_send_wait_ns, &self.channel_send_waits, wait);
    }

    pub fn print(&self) {
        let total = self.timer.elapsed().as_secs_f64();
        let completed = self.completed_files.load(Ordering::Relaxed);
        let bytes_read = self.total_bytes_read.load(Ordering::Relaxed);
        let chunks_read = self.total_chunks_read.load(Ordering::Relaxed);

        println!("\n================== READER STATS ===================");
        println!("Active time:                         {total:.2}s");
        println!("Files succeeded / failed:            {completed} / {}", self.failed_files.load(Ordering::Relaxed));
        println!("Files/sec:                           {:.2}", if total > 0.0 { completed as f64 / total } else { 0.0 });
        println!("Bytes read:                          {:.2} MB ({chunks_read} chunks)", mib(bytes_read));
        println!("Reads/sec:                           {:.2}", if total > 0.0 { chunks_read as f64 / total } else { 0.0 });
        println!("Data per read:                       {:.2} KB", per(bytes_read as f64 / 1024.0, chunks_read));
        println!("Waiting for files:                   {:.2}s ({} times)", secs(&self.files_recv_wait_ns), count(&self.files_recv_waits));
        println!("Waiting for reader slot:             {:.2}s ({} times)", secs(&self.waiting_reader_slot_ns), count(&self.reader_slot_waits));

        // Per chunk averages: total time / number of chunks. Percent is the share of one chunk's total.
        let read = per(secs(&self.total_read_time_ns), chunks_read);
        let send = per(secs(&self.channel_send_wait_ns), chunks_read);
        let memory = per(secs(&self.memory_wait_ns), chunks_read);
        let chunk_total = read + send + memory;
        let share = |t: f64| if chunk_total > 0.0 { t / chunk_total * 100.0 } else { 0.0 };
        println!("\nAverage per chunk ({chunk_total:.3}s total):");
        println!("  Read time:                         {read:.3}s ({:.2}%)", share(read));
        println!("  Channel send wait:                 {send:.3}s ({:.2}%)", share(send));
        println!("  Memory wait:                       {memory:.3}s ({:.2}%)", share(memory));
        println!("\nTimes waited (of {chunks_read} chunks):");
        println!("  Channel send:                      {}", count(&self.channel_send_waits));
        println!("  Memory:                            {}", count(&self.memory_waits));
        println!("===================================================\n");
    }
}

#[derive(Default)]
pub struct UploaderStats {
    pub timer: StageTimer,
    pub total_bytes_uploaded: AtomicU64,
    pub uploaded_files: AtomicU64,
    pub total_upload_chunks: AtomicU64,
    pub failed_uploads: AtomicU64,
    // Added over all uploads running in parallel
    pub total_network_call_time_ns: AtomicU64,
    // Main loop waiting for a free upload thread (single task, so real time)
    pub waiting_upload_slot_ns: AtomicU64,
    pub upload_slot_waits: AtomicU64,
    // Waiting in the bandwidth limiter before a request is sent (added over all uploads)
    pub limiter_wait_ns: AtomicU64,
    pub limiter_waits: AtomicU64,
    // Waiting for the previous stage to send a chunk (single task, so real time)
    pub chunks_recv_wait_ns: AtomicU64,
    pub chunks_recv_waits: AtomicU64,
}

impl UploaderStats {
    pub fn record_waiting_upload_slot(&self, wait: Option<Duration>) {
        add_wait(&self.waiting_upload_slot_ns, &self.upload_slot_waits, wait);
    }

    pub fn record_chunks_recv_wait(&self, wait: Option<Duration>) {
        add_wait(&self.chunks_recv_wait_ns, &self.chunks_recv_waits, wait);
    }

    pub fn record_limiter_wait(&self, wait: Option<Duration>) {
        add_wait(&self.limiter_wait_ns, &self.limiter_waits, wait);
    }

    // Time of the HTTP request only (limiter wait is recorded separately)
    pub fn record_network_call(&self, duration: Duration) {
        add(&self.total_network_call_time_ns, duration);
    }

    pub fn record_file_uploaded(&self) {
        self.uploaded_files.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_upload_failure(&self) {
        self.failed_uploads.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_upload(&self, bytes: usize) {
        self.total_bytes_uploaded.fetch_add(bytes as u64, Ordering::Relaxed);
        self.total_upload_chunks.fetch_add(1, Ordering::Relaxed);
    }

    pub fn print(&self) {
        let total = self.timer.elapsed().as_secs_f64();
        let bytes_uploaded = self.total_bytes_uploaded.load(Ordering::Relaxed);
        let upload_chunks = self.total_upload_chunks.load(Ordering::Relaxed);

        println!("\n================== UPLOADER STATS =================");
        println!("Active time:                         {total:.2}s");
        println!("Uploads succeeded / failed:          {upload_chunks} / {}", self.failed_uploads.load(Ordering::Relaxed));
        println!("Bytes uploaded:                      {:.2} MB", mib(bytes_uploaded));
        println!("Data per upload:                     {:.2} KB", per(bytes_uploaded as f64 / 1024.0, upload_chunks));
        println!("Throughput:                          {:.2} Mbps", if total > 0.0 { bytes_uploaded as f64 * 8.0 / 1e6 / total } else { 0.0 });
        println!("Waiting for chunks:                  {:.2}s ({} times)", secs(&self.chunks_recv_wait_ns), count(&self.chunks_recv_waits));
        println!("Waiting for upload thread:           {:.2}s ({} times)", secs(&self.waiting_upload_slot_ns), count(&self.upload_slot_waits));
        println!("Waiting for bandwidth limit:         {:.2}s ({} times, added over all uploads)", secs(&self.limiter_wait_ns), count(&self.limiter_waits));

        let attempts = upload_chunks + self.failed_uploads.load(Ordering::Relaxed);
        let slot = per(secs(&self.waiting_upload_slot_ns), attempts);
        let limiter = per(secs(&self.limiter_wait_ns), attempts);
        let call = per(secs(&self.total_network_call_time_ns), attempts);
        let chunk_total = slot + limiter + call;
        let share = |t: f64| if chunk_total > 0.0 { t / chunk_total * 100.0 } else { 0.0 };
        println!("\nAverage per chunk, failed ones included ({chunk_total:.3}s total):");
        println!("  Upload thread wait:                {slot:.3}s ({:.2}%)", share(slot));
        println!("  Bandwidth limit wait:              {limiter:.3}s ({:.2}%)", share(limiter));
        println!("  Network call time:                 {call:.3}s ({:.2}%)", share(call));
        println!("===================================================\n");
    }
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn per(total: f64, n: u64) -> f64 {
    if n > 0 { total / n as f64 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mib_converts_bytes() {
        assert_eq!(mib(0), 0.0);
        assert_eq!(mib(1024 * 1024), 1.0);
        assert_eq!(mib(3 * 1024 * 1024 / 2), 1.5);
    }

    #[test]
    fn per_never_divides_by_zero() {
        assert_eq!(per(10.0, 0), 0.0);
        assert_eq!(per(10.0, 4), 2.5);
    }

    #[test]
    fn add_wait_counts_only_real_waits() {
        let (time, count) = (AtomicU64::new(0), AtomicU64::new(0));
        add_wait(&time, &count, None);
        assert_eq!((time.load(Ordering::Relaxed), count.load(Ordering::Relaxed)), (0, 0));

        add_wait(&time, &count, Some(Duration::from_millis(5)));
        add_wait(&time, &count, Some(Duration::from_millis(7)));
        assert_eq!(time.load(Ordering::Relaxed), 12_000_000);
        assert_eq!(count.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn reader_stats_add_up() {
        let stats = ReaderStats::default();
        stats.record_read(1000, Duration::from_millis(10));
        stats.record_read(500, Duration::from_millis(20));
        stats.record_file_completed();
        stats.record_file_failed();
        stats.record_file_failed();
        stats.record_memory_wait(Some(Duration::from_secs(1)));
        stats.record_memory_wait(None);
        stats.record_channel_send_wait(None);
        stats.record_waiting_reader_slot(Some(Duration::from_secs(2)));

        assert_eq!(stats.total_bytes_read.load(Ordering::Relaxed), 1500);
        assert_eq!(stats.total_chunks_read.load(Ordering::Relaxed), 2);
        assert_eq!(stats.total_read_time_ns.load(Ordering::Relaxed), 30_000_000);
        assert_eq!(stats.completed_files.load(Ordering::Relaxed), 1);
        assert_eq!(stats.failed_files.load(Ordering::Relaxed), 2);
        assert_eq!(stats.memory_waits.load(Ordering::Relaxed), 1);
        assert_eq!(stats.channel_send_waits.load(Ordering::Relaxed), 0);
        assert_eq!(stats.reader_slot_waits.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn uploader_stats_add_up() {
        let stats = UploaderStats::default();
        stats.record_upload(2000);
        stats.record_upload(1000);
        stats.record_upload_failure();
        stats.record_network_call(Duration::from_millis(40));
        stats.record_limiter_wait(Some(Duration::from_millis(10)));
        stats.record_limiter_wait(None);
        stats.record_waiting_upload_slot(None);

        assert_eq!(stats.total_bytes_uploaded.load(Ordering::Relaxed), 3000);
        assert_eq!(stats.total_upload_chunks.load(Ordering::Relaxed), 2);
        assert_eq!(stats.failed_uploads.load(Ordering::Relaxed), 1);
        assert_eq!(stats.total_network_call_time_ns.load(Ordering::Relaxed), 40_000_000);
        assert_eq!(stats.limiter_waits.load(Ordering::Relaxed), 1);
        assert_eq!(stats.upload_slot_waits.load(Ordering::Relaxed), 0);
    }

    // Printing with nothing recorded (zero chunks, zero time, zero threads) must not panic or divide by zero
    #[test]
    fn printing_empty_stats_does_not_panic() {
        ScannerStats::default().print(0);
        ReaderStats::default().print();
        UploaderStats::default().print();
    }

    #[test]
    fn printing_filled_stats_does_not_panic() {
        let scanner = ScannerStats::default();
        scanner.record_directory_found();
        scanner.record_file_sent(100, Some(Duration::from_secs(1)));
        scanner.record_directory_send_wait(None);
        scanner.record_free_thread_wait(Duration::from_secs(5), true); // more than the total
        scanner.print(4);
    }
}
