use super::StageTimer;
use super::common::{add, add_wait, count, mib, print_time, print_wait, secs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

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
