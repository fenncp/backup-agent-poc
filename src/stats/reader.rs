use super::StageTimer;
use super::common::{add, add_wait, count, mib, per, print_time, print_wait, secs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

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
        self.files_opened.fetch_add(1, Ordering::Relaxed);
        add(&self.open_time_ns, duration);
    }

    pub fn record_metadata(&self, duration: Duration) {
        add(&self.metadata_time_ns, duration);
    }

    pub fn record_read(&self, bytes: usize, duration: Duration) {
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

    pub fn print_brief(&self) {
        let reads = self.total_chunks_read.load(Ordering::Relaxed);
        let read_time = secs(&self.read_time_ns);
        println!("Read time per Request:     {:.3} ms per read ({read_time:.2}s total)", per(read_time, reads) * 1000.0);
        // Per chunk: chunks that did not wait count as 0
        let wait = secs(&self.channel_send_wait_ns);
        println!("Channel send:              {:.3} ms per chunk ({wait:.2}s total)", per(wait, reads) * 1000.0);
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
