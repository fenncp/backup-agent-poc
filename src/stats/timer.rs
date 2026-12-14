use std::sync::OnceLock;
use std::time::{Duration, Instant};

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
