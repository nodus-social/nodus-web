//! When a settled page is written as progress.
//!
//! The reader writes `{status_id, page_index}` to the progress endpoint after the page has
//! been still for 500 ms, and immediately on `visibilitychange`/`pagehide`. Both are the
//! same decision, so both ask this one timer: a navigation pushes the deadline out, and a
//! hide flushes whatever is pending. Timestamps are caller-supplied milliseconds, which is
//! what makes the arithmetic testable without a clock.

/// How long the page must be still before a progress write is due.
pub const SETTLE_MS: u64 = 500;

/// The debounce in front of a progress write.
///
/// A write is due only after `SETTLE_MS` has passed since the last settled position. A read
/// that finds it due clears the deadline, so one settle produces one write rather than one
/// per timer tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settle {
    due_at: Option<u64>,
}

impl Settle {
    /// A timer with nothing pending.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a settled position at `now_ms`, pushing the deadline out.
    pub fn touch(&mut self, now_ms: u64) {
        self.due_at = Some(now_ms.saturating_add(SETTLE_MS));
    }

    /// Whether a write is due by `now_ms`.
    #[must_use]
    pub fn due(&self, now_ms: u64) -> bool {
        self.due_at.is_some_and(|due_at| now_ms >= due_at)
    }

    /// Whether a write is due, clearing it when it is.
    pub fn take(&mut self, now_ms: u64) -> bool {
        if self.due(now_ms) {
            self.due_at = None;
            true
        } else {
            false
        }
    }

    /// Whether anything is pending, without asking the clock.
    #[must_use]
    pub fn pending(&self) -> bool {
        self.due_at.is_some()
    }

    /// Flushes a pending write for `visibilitychange`/`pagehide`.
    ///
    /// Unlike [`Settle::take`] this does not wait for the 500 ms: leaving the page is the
    /// last chance to record where the reader was.
    pub fn flush(&mut self) -> bool {
        self.due_at.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{SETTLE_MS, Settle};

    #[test]
    fn a_settled_page_is_not_written_before_the_window_closes() {
        let mut settle = Settle::new();
        settle.touch(1_000);
        assert!(!settle.due(1_000 + SETTLE_MS - 1));
        assert!(!settle.take(1_000 + SETTLE_MS - 1));
        assert!(settle.pending());
    }

    #[test]
    fn a_settled_page_is_written_once_after_the_window() {
        let mut settle = Settle::new();
        settle.touch(1_000);
        assert!(settle.due(1_000 + SETTLE_MS));
        assert!(settle.take(1_000 + SETTLE_MS));
        assert!(!settle.take(1_000 + SETTLE_MS));
        assert!(!settle.pending());
    }

    #[test]
    fn another_navigation_restarts_the_window() {
        let mut settle = Settle::new();
        settle.touch(1_000);
        settle.touch(1_300);
        assert!(!settle.due(1_700));
        assert!(settle.due(1_800));
    }

    #[test]
    fn hiding_the_page_flushes_a_pending_write() {
        let mut settle = Settle::new();
        settle.touch(1_000);
        assert!(!settle.due(1_010));
        assert!(settle.flush());
        assert!(!settle.flush());
    }
}
