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
    // Time of each chunk from the start of its read until its request is sent (added over all chunks)
    pub read_to_sent_ns: AtomicU64,
    pub read_to_sent_chunks: AtomicU64,
    // The same waits and request time, counted once for every chunk in the request,
    // so their per chunk averages add up to the read to sent time
    pub chunk_upload_slot_wait_ns: AtomicU64,
    pub chunk_limiter_wait_ns: AtomicU64,
    pub chunk_network_call_ns: AtomicU64,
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

    // `chunks`: number of chunks in the request
    pub fn record_waiting_upload_slot(&self, wait: Option<Duration>, chunks: usize) {
        add_wait(&self.waiting_upload_slot_ns, &self.upload_slot_waits, wait);
        add(&self.chunk_upload_slot_wait_ns, wait.unwrap_or_default() * chunks as u32);
    }

    pub fn record_limiter_wait(&self, wait: Option<Duration>, chunks: usize) {
        add_wait(&self.limiter_wait_ns, &self.limiter_waits, wait);
        add(&self.chunk_limiter_wait_ns, wait.unwrap_or_default() * chunks as u32);
    }

    // Time of the HTTP request only (limiter wait is recorded separately)
    pub fn record_network_call(&self, body_size: usize, duration: Duration, chunks: usize) {
        self.bytes_sent.fetch_add(body_size as u64, Ordering::Relaxed);
        self.requests.fetch_add(1, Ordering::Relaxed);
        add(&self.total_network_call_time_ns, duration);
        add(&self.chunk_network_call_ns, duration * chunks as u32);
    }

    pub fn record_read_to_sent(&self, duration: Duration) {
        add_wait(&self.read_to_sent_ns, &self.read_to_sent_chunks, Some(duration));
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

    pub fn print_brief(&self) {
        let chunks = count(&self.read_to_sent_chunks);
        // Per chunk: a request's time counts once for each chunk in it, so these add up to read to sent
        // Waiting: for a free upload thread and for bandwidth
        for (name, time) in [
            ("Waiting:", secs(&self.chunk_upload_slot_wait_ns) + secs(&self.chunk_limiter_wait_ns)),
            ("Upload time per request:", secs(&self.chunk_network_call_ns)),
            ("Read to sent:", secs(&self.read_to_sent_ns)),
        ] {
            println!("{name:<27}{:.3} ms per chunk ({time:.2}s total)", per(time, chunks) * 1000.0);
        }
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

        println!("\n================== UPLOADER STATS =================");
        println!("Active time:                          {total:.2}s");
        println!("Chunks succeeded / failed:            {chunks} / {failed}");
        println!("Files uploaded:                       {files}");
        println!("Data uploaded:                        {:.2} MB", mib(bytes));
        println!("Overall throughput:                   {:.1} Mbps", if total > 0.0 { bytes as f64 * 8.0 / 1e6 / total } else { 0.0 });

        // Added over all uploads running in parallel
        // One request carries one chunk, or a batch of chunks with batch uploads
        let requests = count(&self.requests);
        // Throughput of one request = data sent / summed request time
        let speed = if upload_time > 0.0 { count(&self.bytes_sent) as f64 * 8.0 / 1e6 / upload_time } else { 0.0 };
        println!("\nUpload time (network calls only, no waits):");
        println!("  Time per request:                   {:.3} ms ({upload_time:.2}s total)", per(upload_time, requests) * 1000.0);
        println!("  Throughput per request:             {speed:.1} Mbps");
        println!("  Requests:                           {requests} ({:.1} chunks per request)", per((chunks + failed) as f64, requests));

        println!("\nWaits (average per wait):");
        print_wait("Waiting for free upload thread", &self.upload_slot_waits, &self.waiting_upload_slot_ns);
        print_wait("Waiting for bandwidth limit", &self.limiter_waits, &self.limiter_wait_ns);
        println!("  Total:                              {wait_time:.2}s");

        // The read, channel, batching, upload thread and bandwidth waits, plus the request itself
        println!("\nChunk time from read to request sent:");
        print_time("Read to sent", "chunk", secs(&self.read_to_sent_ns), count(&self.read_to_sent_chunks));
        println!("===================================================\n");
    }
}
