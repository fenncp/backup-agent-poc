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

#[derive(Default)]
pub struct ScannerStats {
    pub directories_found: AtomicU64,
    pub total_files: AtomicU64,
    pub total_bytes: AtomicU64,
    pub timer: StageTimer,
    // Time of read_dir only (reading the directory listing), and how many calls
    pub scan_work_ns: AtomicU64,
    pub io_calls: AtomicU64,
    // Time and number of the metadata calls, one per file
    pub metadata_time_ns: AtomicU64,
    pub metadata_calls: AtomicU64,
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

pub(crate) fn add_wait(time: &AtomicU64, count: &AtomicU64, wait: Option<Duration>) {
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
    pub fn record_scan_work(&self, work: Duration, io_calls: u64) {
        add(&self.scan_work_ns, work);
        self.io_calls.fetch_add(io_calls, Ordering::Relaxed);
    }

    pub fn record_metadata(&self, duration: Duration) {
        self.metadata_calls.fetch_add(1, Ordering::Relaxed);
        add(&self.metadata_time_ns, duration);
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

    fn wait_time(&self) -> f64 {
        secs(&self.free_thread_wait_ns) + secs(&self.directory_send_wait_ns) + secs(&self.files_send_wait_ns)
    }

    pub fn print(&self, directory: &str) {
        let total = self.timer.elapsed().as_secs_f64();
        let files = count(&self.total_files);
        let directories = count(&self.directories_found);
        let read_dir_time = secs(&self.scan_work_ns);
        let read_dir_calls = count(&self.io_calls);
        let metadata_time = secs(&self.metadata_time_ns);
        let metadata_calls = count(&self.metadata_calls);

        println!("\n================== SCANNER STATS ==================");
        println!("Root directory:                       {directory}");
        println!("Active time:                          {total:.2}s");
        println!("Found:                                {directories} directories, {files} files ({:.2} MB)", mib(count(&self.total_bytes)));

        // Added over all scan threads running in parallel
        println!("\nScan time (no waits, all directories):");
        print_time("Read dir", "directory", read_dir_time, read_dir_calls);
        print_time("Metadata", "file", metadata_time, metadata_calls);
        println!("  Total:                              {:.2}s", read_dir_time + metadata_time);

        println!("\nWaits (average per wait):");
        print_wait("Waiting for free scan thread", &self.free_thread_waits, &self.free_thread_wait_ns);
        print_wait("Waiting for sending directory", &self.directory_send_waits, &self.directory_send_wait_ns);
        print_wait("Waiting for sending file", &self.files_send_waits, &self.files_send_wait_ns);
        println!("  Total:                              {:.2}s", self.wait_time());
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
    // File open and data read, without waits. Added over all readers running in parallel
    pub open_time_ns: AtomicU64,
    pub files_opened: AtomicU64,
    pub read_time_ns: AtomicU64,
    // Time of the metadata call that gets the file size
    pub metadata_time_ns: AtomicU64,
    // Waits, and how many times a wait actually happened (not free right away)
    pub channel_send_wait_ns: AtomicU64,
    pub memory_wait_ns: AtomicU64,
    pub waiting_reader_slot_ns: AtomicU64, // file spawner loop (single task, so real time)
    pub reader_slot_waits: AtomicU64,
    pub memory_waits: AtomicU64,
    pub channel_send_waits: AtomicU64,
}

impl ReaderStats {
    // Open + metadata + read
    fn work_time(&self) -> f64 {
        secs(&self.open_time_ns) + secs(&self.metadata_time_ns) + secs(&self.read_time_ns)
    }

    fn wait_time(&self) -> f64 {
        secs(&self.waiting_reader_slot_ns) + secs(&self.memory_wait_ns) + secs(&self.channel_send_wait_ns)
    }

    // (read time, wait time) per file. Failed files are counted too, as their time is recorded
    pub fn per_file(&self) -> (f64, f64) {
        let files = count(&self.completed_files) + count(&self.failed_files);
        (per(self.work_time(), files), per(self.wait_time(), files))
    }

    pub fn record_file_completed(&self) {
        self.completed_files.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_file_failed(&self) {
        self.failed_files.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_open(&self, duration: Duration) {
        self.timer.start();
        self.files_opened.fetch_add(1, Ordering::Relaxed);
        add(&self.open_time_ns, duration);
    }

    pub fn record_metadata(&self, duration: Duration) {
        add(&self.metadata_time_ns, duration);
    }

    pub fn record_read(&self, bytes: usize, duration: Duration) {
        self.timer.start();
        self.total_bytes_read.fetch_add(bytes as u64, Ordering::Relaxed);
        self.total_chunks_read.fetch_add(1, Ordering::Relaxed);
        add(&self.read_time_ns, duration);
    }

    // The record_*_wait functions take None when there was no wait
    pub fn record_waiting_reader_slot(&self, wait: Option<Duration>) {
        add_wait(&self.waiting_reader_slot_ns, &self.reader_slot_waits, wait);
    }

    pub fn record_memory_wait(&self, wait: Option<Duration>) {
        add_wait(&self.memory_wait_ns, &self.memory_waits, wait);
    }

    pub fn record_channel_send_wait(&self, wait: Option<Duration>) {
        add_wait(&self.channel_send_wait_ns, &self.channel_send_waits, wait);
    }

    pub fn print(&self) {
        let total = self.timer.elapsed().as_secs_f64();
        let completed = self.completed_files.load(Ordering::Relaxed);
        let bytes_read = self.total_bytes_read.load(Ordering::Relaxed);
        let reads = self.total_chunks_read.load(Ordering::Relaxed);

        let read_time = secs(&self.read_time_ns);
        let wait_time = self.wait_time();
        // Data read only, the open time is not part of it
        let rate = |amount: f64| if read_time > 0.0 { amount / read_time } else { 0.0 };

        println!("\n================== READER STATS ===================");
        println!("Active time:                         {total:.2}s");
        println!("Files succeeded / failed:            {completed} / {}", self.failed_files.load(Ordering::Relaxed));
        println!("Data read:                           {:.2} MB ({reads} reads)", mib(bytes_read));

        let (read_per_file, wait_per_file) = self.per_file();
        let share = |t: f64| if read_per_file + wait_per_file > 0.0 { t / (read_per_file + wait_per_file) * 100.0 } else { 0.0 };

        // Added over all files and readers. Open and metadata happen once per file, read once per chunk
        let opens = count(&self.files_opened);
        println!("\nRead time (no waits, all files):");
        print_time("File open", "open", secs(&self.open_time_ns), opens);
        print_time("Metadata", "call", secs(&self.metadata_time_ns), opens);
        print_time("Data read", "read", read_time, reads);
        println!("  Total:                             {:.2}s", self.work_time());
        println!("  Per file:                          {:.3} ms ({:.0}% of file time)", read_per_file * 1000.0, share(read_per_file));
        println!("  Throughput:                        {:.1} MB/s", rate(mib(bytes_read)));
        println!("  IOPS:                              {:.1} reads/s", rate(reads as f64));

        println!("\nWaits (average per wait):");
        print_wait("Reader thread", &self.reader_slot_waits, &self.waiting_reader_slot_ns);
        print_wait("Memory", &self.memory_waits, &self.memory_wait_ns);
        print_wait("Channel send", &self.channel_send_waits, &self.channel_send_wait_ns);
        println!("  Total:                             {wait_time:.2}s");
        println!("  Per file:                          {:.3} ms ({:.0}% of file time)", wait_per_file * 1000.0, share(wait_per_file));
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
    // Body size and number of all requests, failed ones too, so they match the time above
    pub bytes_sent: AtomicU64,
    pub requests: AtomicU64,
    // Main loop waiting for a free upload thread (single task, so real time)
    pub waiting_upload_slot_ns: AtomicU64,
    pub upload_slot_waits: AtomicU64,
    // Waiting in the bandwidth limiter before a request is sent (added over all uploads)
    pub limiter_wait_ns: AtomicU64,
    pub limiter_waits: AtomicU64,
}

impl UploaderStats {
    fn wait_time(&self) -> f64 {
        secs(&self.waiting_upload_slot_ns) + secs(&self.limiter_wait_ns)
    }

    // (upload time, wait time) per uploaded file
    pub fn per_file(&self) -> (f64, f64) {
        let files = count(&self.uploaded_files);
        (per(secs(&self.total_network_call_time_ns), files), per(self.wait_time(), files))
    }

    pub fn record_waiting_upload_slot(&self, wait: Option<Duration>) {
        add_wait(&self.waiting_upload_slot_ns, &self.upload_slot_waits, wait);
    }

    pub fn record_limiter_wait(&self, wait: Option<Duration>) {
        add_wait(&self.limiter_wait_ns, &self.limiter_waits, wait);
    }

    // Time of the HTTP request only (limiter wait is recorded separately)
    pub fn record_network_call(&self, body_size: usize, duration: Duration) {
        self.bytes_sent.fetch_add(body_size as u64, Ordering::Relaxed);
        self.requests.fetch_add(1, Ordering::Relaxed);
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
        let bytes = count(&self.total_bytes_uploaded);
        let chunks = count(&self.total_upload_chunks);
        let failed = count(&self.failed_uploads);
        let files = count(&self.uploaded_files);

        // Includes the time of failed requests too
        let upload_time = secs(&self.total_network_call_time_ns);
        let wait_time = self.wait_time();
        let (upload_per_file, wait_per_file) = self.per_file();
        let share = |t: f64| if upload_per_file + wait_per_file > 0.0 { t / (upload_per_file + wait_per_file) * 100.0 } else { 0.0 };

        println!("\n================== UPLOADER STATS =================");
        println!("Active time:                          {total:.2}s");
        println!("Chunks succeeded / failed:            {chunks} / {failed}");
        println!("Files uploaded:                       {files}");
        println!("Data uploaded:                        {:.2} MB", mib(bytes));
        println!("Overall throughput:                   {:.1} Mbps", if total > 0.0 { bytes as f64 * 8.0 / 1e6 / total } else { 0.0 });

        // Added over all uploads running in parallel
        println!("\nUpload time (network calls only):");
        print_time("Request", "request", upload_time, count(&self.requests));
        let speed = if upload_time > 0.0 { count(&self.bytes_sent) as f64 * 8.0 / 1e6 / upload_time } else { 0.0 };
        println!("  Speed per request:                  {speed:.1} Mbps");
        println!("  Per file:                           {:.3} ms ({:.0}% of file time)", upload_per_file * 1000.0, share(upload_per_file));

        println!("\nWaits (average per wait):");
        print_wait("Waiting for free upload thread", &self.upload_slot_waits, &self.waiting_upload_slot_ns);
        print_wait("Waiting for bandwidth limit", &self.limiter_waits, &self.limiter_wait_ns);
        println!("  Total:                              {wait_time:.2}s");
        println!("  Per file:                           {:.3} ms ({:.0}% of file time)", wait_per_file * 1000.0, share(wait_per_file));
        println!("===================================================\n");
    }
}

// "  Name:   0.925 ms per <unit> (1.20s total)"
fn print_time(name: &str, unit: &str, time: f64, calls: u64) {
    println!("  {:<36}{:.3} ms per {unit} ({time:.2}s total)", format!("{name}:"), per(time, calls) * 1000.0);
}

// "  Name:   2.591 ms per wait (3049 times, 7.90s total)"
fn print_wait(name: &str, waits: &AtomicU64, time: &AtomicU64) {
    let (waits, time) = (count(waits), secs(time));
    println!("  {:<36}{:.3} ms per wait ({waits} times, {time:.2}s total)", format!("{name}:"), per(time, waits) * 1000.0);
}

pub(crate) fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

pub(crate) fn per(total: f64, n: u64) -> f64 {
    if n > 0 { total / n as f64 } else { 0.0 }
}
