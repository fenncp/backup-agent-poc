use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[derive(Default)]
pub struct ScannerStats {
    pub directories_sent: AtomicU64,
    // Most directories queued in pending_dirs at once (the scanner's memory high point)
    pub peak_pending_dirs: AtomicU64,
    pub total_files: AtomicU64,

    // Scan threads: time spent scanning and waiting for channel room (added over all threads)
    pub send_ns: AtomicU64,

    // Coordinator loop (single thread, so these add up to the real total time)
    pub coord_waiting_ns: AtomicU64,
    pub coord_idle_ns: AtomicU64,
}

fn add(counter: &AtomicU64, d: Duration) {
    counter.fetch_add(d.as_nanos() as u64, Ordering::Relaxed);
}

fn secs(counter: &AtomicU64) -> f64 {
    counter.load(Ordering::Relaxed) as f64 / 1e9
}

impl ScannerStats {
    pub fn record_directory_send(&self, wait: Duration) {
        self.directories_sent.fetch_add(1, Ordering::Relaxed);
        add(&self.send_ns, wait);
    }

    pub fn record_pending_dirs(&self, len: usize) {
        self.peak_pending_dirs.fetch_max(len as u64, Ordering::Relaxed);
    }

    pub fn record_directory_scan(&self, files: u64) {
        self.total_files.fetch_add(files, Ordering::Relaxed);
    }

    pub fn record_coordinator(&self, waiting: Duration, idle: Duration) {
        add(&self.coord_waiting_ns, waiting);
        add(&self.coord_idle_ns, idle);
    }

    pub fn print(&self, total_time: Duration, threads: usize) {
        let total = total_time.as_secs_f64();
        let pct = |t: f64, of: f64| if of > 0.0 { t / of * 100.0 } else { 0.0 };

        let sent = self.directories_sent.load(Ordering::Relaxed);
        let files = self.total_files.load(Ordering::Relaxed);
        let peak_pending = self.peak_pending_dirs.load(Ordering::Relaxed);

        println!("\n================== SCANNER STATS ==================");
        println!("Directories found:                    {sent}");
        println!("Files found:                          {files}");
        println!("Files/sec:                            {:.2}", if total > 0.0 { files as f64 / total } else { 0.0 });
        println!("Most directories in main queue:       {peak_pending}");

        let waiting = secs(&self.coord_waiting_ns);
        let sending = secs(&self.send_ns) / threads.max(1) as f64;
        let idle = secs(&self.coord_idle_ns);

        println!("Waiting for free thread:              {waiting:.2}s ({:.0}%)", pct(waiting, total));
        println!("Waiting with no queued directories:   {idle:.2}s ({:.0}%)", pct(idle, total));
        println!("Waiting for channel (avg/thread):     {sending:.2}s ({:.0}%)", pct(sending, total));
        println!("Total time:                           {total:.2}s");

        println!("===================================================\n");
    }
}

#[derive(Default)]
pub struct ReaderStats {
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
}

impl ReaderStats {
    pub fn record_file_completed(&self) {
        self.completed_files.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_file_failed(&self) {
        self.failed_files.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_read(&self, bytes: usize, duration: Duration) {
        self.total_bytes_read.fetch_add(bytes as u64, Ordering::Relaxed);
        self.total_chunks_read.fetch_add(1, Ordering::Relaxed);
        add(&self.total_read_time_ns, duration);
    }

    pub fn record_waiting_reader_slot(&self, duration: Duration) {
        add(&self.waiting_reader_slot_ns, duration);
    }

    pub fn record_memory_wait(&self, duration: Duration) {
        add(&self.memory_wait_ns, duration);
    }

    pub fn record_channel_send_wait(&self, duration: Duration) {
        add(&self.channel_send_wait_ns, duration);
    }

    pub fn print(&self, total_time: Duration) {
        let total = total_time.as_secs_f64();
        let completed = self.completed_files.load(Ordering::Relaxed);
        let bytes_read = self.total_bytes_read.load(Ordering::Relaxed);
        let chunks_read = self.total_chunks_read.load(Ordering::Relaxed);

        println!("\n================== READER STATS ===================");
        println!("Total time:                          {total:.2}s");
        println!("Files succeeded / failed:            {completed} / {}", self.failed_files.load(Ordering::Relaxed));
        println!("Files/sec:                           {:.2}", if total > 0.0 { completed as f64 / total } else { 0.0 });
        println!("Bytes read:                          {:.2} MiB ({chunks_read} chunks)", mib(bytes_read));
        println!("Reads/sec:                           {:.2}", if total > 0.0 { chunks_read as f64 / total } else { 0.0 });
        println!("Data per read:                       {:.2} KB", per(bytes_read as f64 / 1000.0, chunks_read));
        println!("Waiting for reader slot:             {:.2}s", secs(&self.waiting_reader_slot_ns));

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
        println!("===================================================\n");
    }
}

#[derive(Default)]
pub struct UploaderStats {
    pub total_bytes_uploaded: AtomicU64,
    pub total_upload_chunks: AtomicU64,
    pub failed_uploads: AtomicU64,
    // Added over all uploads running in parallel
    pub total_network_call_time_ns: AtomicU64,
    // Main loop waiting for a free upload thread (single task, so real time)
    pub waiting_upload_slot_ns: AtomicU64,
}

impl UploaderStats {
    pub fn record_waiting_upload_slot(&self, duration: Duration) {
        add(&self.waiting_upload_slot_ns, duration);
    }

    pub fn record_upload_failure(&self) {
        self.failed_uploads.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_upload(&self, bytes: usize, duration: Duration) {
        self.total_bytes_uploaded.fetch_add(bytes as u64, Ordering::Relaxed);
        self.total_upload_chunks.fetch_add(1, Ordering::Relaxed);
        add(&self.total_network_call_time_ns, duration);
    }

    pub fn print(&self, total_time: Duration) {
        let total = total_time.as_secs_f64();
        let bytes_uploaded = self.total_bytes_uploaded.load(Ordering::Relaxed);
        let upload_chunks = self.total_upload_chunks.load(Ordering::Relaxed);

        println!("\n================== UPLOADER STATS =================");
        println!("Total time:                          {total:.2}s");
        println!("Uploads succeeded / failed:          {upload_chunks} / {}", self.failed_uploads.load(Ordering::Relaxed));
        println!("Bytes uploaded:                      {:.2} MiB", mib(bytes_uploaded));
        println!("Data per upload:                     {:.2} KB", per(bytes_uploaded as f64 / 1000.0, upload_chunks));
        println!("Throughput:                          {:.2} Mbps", if total > 0.0 { bytes_uploaded as f64 * 8.0 / 1e6 / total } else { 0.0 });
        println!("Waiting for upload thread:           {:.2}s", secs(&self.waiting_upload_slot_ns));

        let slot = per(secs(&self.waiting_upload_slot_ns), upload_chunks);
        let call = per(secs(&self.total_network_call_time_ns), upload_chunks);
        let chunk_total = slot + call;
        let share = |t: f64| if chunk_total > 0.0 { t / chunk_total * 100.0 } else { 0.0 };
        println!("\nAverage per chunk ({chunk_total:.3}s total):");
        println!("  Upload thread wait:                {slot:.3}s ({:.2}%)", share(slot));
        println!("  Upload call time:                  {call:.3}s ({:.2}%)", share(call));
        println!("===================================================\n");
    }
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn per(total: f64, n: u64) -> f64 {
    if n > 0 { total / n as f64 } else { 0.0 }
}
