use super::StageTimer;
use super::common::{add, add_wait, count, mib, per, print_time, print_wait, secs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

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
