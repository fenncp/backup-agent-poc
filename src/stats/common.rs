// Helpers shared by the stage stats: adding times, reading counters and printing lines
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub(super) fn add(counter: &AtomicU64, d: Duration) {
    counter.fetch_add(d.as_nanos() as u64, Ordering::Relaxed);
}

pub(crate) fn add_wait(time: &AtomicU64, count: &AtomicU64, wait: Option<Duration>) {
    if let Some(d) = wait {
        count.fetch_add(1, Ordering::Relaxed);
        add(time, d);
    }
}

pub(super) fn count(counter: &AtomicU64) -> u64 {
    counter.load(Ordering::Relaxed)
}

pub(super) fn secs(counter: &AtomicU64) -> f64 {
    counter.load(Ordering::Relaxed) as f64 / 1e9
}

// "  Name:   0.925 ms per <unit> (1.20s total)"
pub(super) fn print_time(name: &str, unit: &str, time: f64, calls: u64) {
    println!("  {:<36}{:.3} ms per {unit} ({time:.2}s total)", format!("{name}:"), per(time, calls) * 1000.0);
}

// "  Name:   2.591 ms per wait (3049 times, 7.90s total)"
pub(super) fn print_wait(name: &str, waits: &AtomicU64, time: &AtomicU64) {
    let (waits, time) = (count(waits), secs(time));
    println!("  {:<36}{:.3} ms per wait ({waits} times, {time:.2}s total)", format!("{name}:"), per(time, waits) * 1000.0);
}

pub(crate) fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

pub(crate) fn per(total: f64, n: u64) -> f64 {
    if n > 0 { total / n as f64 } else { 0.0 }
}
