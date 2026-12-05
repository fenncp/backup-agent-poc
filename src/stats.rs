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

        println!("\n========== SCANNER STATS ==========");
        println!("Directories found:                    {sent}");
        println!("Files found:                          {files}");
        println!("Files found/sec:                      {:.2}", if total > 0.0 { files as f64 / total } else { 0.0 });
        println!("Most directories in main queue:       {peak_pending}");

        let waiting = secs(&self.coord_waiting_ns);
        let sending = secs(&self.send_ns) / threads.max(1) as f64;

        let idle = secs(&self.coord_idle_ns);
        let busy = (total - waiting - idle).max(0.0);

        println!("Waiting for free thread:              {waiting:.2}s ({:.0}%)", pct(waiting, total));
        println!("No folders left to hand out:          {idle:.2}s ({:.0}%)", pct(idle, total));
        println!("Scan loop working:                    {busy:.2}s ({:.0}%)", pct(busy, total));
        println!("Waiting for channel(avg per thread):  {sending:.2}s ({:.0}%)", pct(sending, total));
        println!("Total time:                           {total:.2}s");

        println!("===================================\n");
    }
}
