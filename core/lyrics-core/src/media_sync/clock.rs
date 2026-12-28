//! Clock abstraction enabling deterministic timeline synchronization tests.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Source of UTC epoch timestamps in milliseconds used by [`crate::media_sync::MediaSyncEngine`].
pub trait Clock: Send + Sync {
    /// Returns the current timestamp in milliseconds.
    fn now_ms(&self) -> i64;
}

/// Production clock backed by [`SystemTime::now`].
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_millis()).ok())
            .unwrap_or(0)
    }
}

/// Deterministic controllable clock for unit tests and CLI playback simulation.
#[derive(Debug)]
pub struct MockClock {
    current_ms: AtomicI64,
}

impl MockClock {
    /// Creates a new [`MockClock`] initialized to `initial_ms`.
    pub fn new(initial_ms: i64) -> Self {
        Self {
            current_ms: AtomicI64::new(initial_ms),
        }
    }

    /// Sets the clock to an exact timestamp in milliseconds.
    pub fn set(&self, now_ms: i64) {
        self.current_ms.store(now_ms, Ordering::SeqCst);
    }

    /// Advances the clock forward (or backward) by `delta_ms` and returns the new timestamp.
    pub fn advance(&self, delta_ms: i64) -> i64 {
        self.current_ms.fetch_add(delta_ms, Ordering::SeqCst) + delta_ms
    }
}

impl Clock for MockClock {
    fn now_ms(&self) -> i64 {
        self.current_ms.load(Ordering::SeqCst)
    }
}
