//! Saved reading positions for browser history entries.
//!
//! Back and Forward restore a scroll offset that was saved while the reader was on the
//! entry they are returning to. The browser owns the history stack, so entries are named
//! by a key stored in `history.state`; two visits to the same URL therefore keep two
//! positions instead of overwriting one another. The client keeps the offsets in this
//! small state machine and owns the DOM calls; the rules for saving, suppressing saves
//! during a restore, and evicting old entries are pure and tested here.

use std::collections::{HashMap, VecDeque};

/// The property of `history.state` that names one history entry.
pub const ENTRY_KEY_FIELD: &str = "nodusScrollKey";

/// How many history entries keep a remembered offset before the oldest is dropped.
pub const MAX_SAVED_SCROLL_POSITIONS: usize = 512;

/// One visible status row and its viewport offset when a reading position was saved.
#[derive(Clone, Debug, PartialEq)]
pub struct ScrollAnchor {
    pub id: String,
    pub top: f64,
}

/// A saved viewport offset and optional status-row anchor for one history entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedScroll {
    pub y: f64,
    pub anchor: Option<ScrollAnchor>,
}

/// The destination and token of one pending Back/Forward restoration.
#[derive(Clone, Debug, PartialEq)]
pub struct RestoreRequest {
    pub key: String,
    pub url: String,
    pub target: f64,
    pub anchor: Option<ScrollAnchor>,
    pub token: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct PendingRestore {
    token: u64,
    target: f64,
}

/// Per-entry scroll memory plus the token that suppresses writes while a restore runs.
#[derive(Debug, Default)]
pub struct ScrollHistory {
    positions: HashMap<String, SavedScroll>,
    order: VecDeque<String>,
    active: Option<(String, String)>,
    pending: Option<PendingRestore>,
    sequence: u64,
}

impl ScrollHistory {
    /// An empty scroll memory.
    #[must_use]
    pub fn new() -> Self {
        Self {
            positions: HashMap::new(),
            order: VecDeque::new(),
            active: None,
            pending: None,
            sequence: 0,
        }
    }

    /// The key for a history entry: its stored key, or the URL when no key was written.
    #[must_use]
    pub fn entry_key(state_key: Option<&str>, url: &str) -> String {
        match state_key {
            Some(key) if !key.trim().is_empty() => key.to_owned(),
            _ => format!("url:{url}"),
        }
    }

    /// Whether an entry has been made active yet.
    #[must_use]
    pub fn has_active(&self) -> bool {
        self.active.is_some()
    }

    /// Makes `(key, url)` the entry currently on screen without touching its saved offset.
    pub fn activate(&mut self, key: impl Into<String>, url: impl Into<String>) {
        self.active = Some((key.into(), url.into()));
    }

    /// The saved offset for `key`, when one was ever recorded.
    #[must_use]
    pub fn recall(&self, key: &str) -> Option<f64> {
        self.positions.get(key).map(|saved| saved.y)
    }

    /// The saved row anchor for `key`, when one was recorded.
    #[must_use]
    pub fn recall_anchor(&self, key: &str) -> Option<ScrollAnchor> {
        self.positions
            .get(key)
            .and_then(|saved| saved.anchor.clone())
    }

    /// The full saved scroll position for `key`.
    #[must_use]
    pub fn saved(&self, key: &str) -> Option<SavedScroll> {
        self.positions.get(key).cloned()
    }

    /// The currently active entry's key and saved position, for persistence.
    #[must_use]
    pub fn active_snapshot(&self) -> Option<(String, SavedScroll)> {
        let (key, _) = self.active.as_ref()?;
        Some((
            key.clone(),
            self.positions.get(key).cloned().unwrap_or_default(),
        ))
    }

    fn remember_entry(&mut self, key: String, saved: SavedScroll) {
        if !self.positions.contains_key(&key) {
            if self.order.len() >= MAX_SAVED_SCROLL_POSITIONS
                && let Some(oldest) = self.order.pop_front()
            {
                self.positions.remove(&oldest);
            }
            self.order.push_back(key.clone());
        }
        self.positions.insert(key, saved);
    }

    /// Restores a persisted saved position for an entry without making it active.
    pub fn remember(&mut self, key: impl Into<String>, y: f64, anchor: Option<ScrollAnchor>) {
        if !y.is_finite() {
            return;
        }
        self.remember_entry(
            key.into(),
            SavedScroll {
                y: y.max(0.0),
                anchor,
            },
        );
    }

    /// Remembers the current viewport offset for the active entry, keeping any anchor.
    ///
    /// While a restore is pending the browser may clamp a scroll to zero because the
    /// destination screen has not finished painting; ignoring that write keeps the saved
    /// offset intact for the frames that still have to arrive.
    pub fn save(&mut self, y: f64) {
        if self.pending.is_some() || !y.is_finite() {
            return;
        }
        let Some((key, _)) = &self.active else {
            return;
        };
        let key = key.clone();
        let anchor = self
            .positions
            .get(&key)
            .and_then(|saved| saved.anchor.clone());
        self.remember_entry(
            key,
            SavedScroll {
                y: y.max(0.0),
                anchor,
            },
        );
    }

    /// Saves the viewport offset together with the visible row anchor.
    pub fn save_view(&mut self, y: f64, anchor: Option<ScrollAnchor>) {
        if self.pending.is_some() || !y.is_finite() {
            return;
        }
        let Some((key, _)) = &self.active else {
            return;
        };
        let key = key.clone();
        self.remember_entry(
            key,
            SavedScroll {
                y: y.max(0.0),
                anchor,
            },
        );
    }

    /// Saves the current entry, cancels any pending restore, and activates a new entry.
    ///
    /// A forward navigation while a Back/Forward restore is in flight must not write the
    /// partial clamped offset over the destination's remembered offset, and the new screen
    /// must not inherit the old restore.
    pub fn push_entry(&mut self, y: f64, key: impl Into<String>, url: impl Into<String>) {
        self.save(y);
        self.pending = None;
        self.activate(key, url);
    }

    /// Records the leaving entry and starts restoring `(key, url)`.
    ///
    /// Saves while this request is pending are ignored until [`Self::finish_restore`] or
    /// [`Self::cancel_restore`] is called.
    pub fn pop_to(
        &mut self,
        y: f64,
        key: impl Into<String>,
        url: impl Into<String>,
    ) -> RestoreRequest {
        self.save(y);
        let key = key.into();
        let url = url.into();
        self.begin_restore(key, url)
    }

    /// Makes a destination active and starts restoring its saved offset/anchor.
    ///
    /// Used both by Back/Forward and by the initial hydration restore of a persisted
    /// position. Unlike [`Self::pop_to`] it does not save the current viewport first.
    pub fn begin_restore(
        &mut self,
        key: impl Into<String>,
        url: impl Into<String>,
    ) -> RestoreRequest {
        let key = key.into();
        let url = url.into();
        self.active = Some((key.clone(), url.clone()));
        let target = self.recall(&key).unwrap_or(0.0);
        let anchor = self.recall_anchor(&key);
        self.sequence = self.sequence.wrapping_add(1);
        let token = self.sequence;
        self.pending = Some(PendingRestore { token, target });
        RestoreRequest {
            key,
            url,
            target,
            anchor,
            token,
        }
    }

    /// Whether a restore is still in flight.
    #[must_use]
    pub fn is_restoring(&self) -> bool {
        self.pending.is_some()
    }

    /// Whether `token` still names the restore in flight.
    #[must_use]
    pub fn is_restoring_token(&self, token: u64) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| pending.token == token)
    }

    /// Clears the pending restore when `token` is still the current one.
    pub fn finish_restore(&mut self, token: u64) -> bool {
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.token == token)
        {
            self.pending = None;
            true
        } else {
            false
        }
    }

    /// Drops any pending restore, returning whether one was active.
    pub fn cancel_restore(&mut self) -> bool {
        self.pending.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_SAVED_SCROLL_POSITIONS, ScrollAnchor, ScrollHistory};

    #[test]
    fn entries_with_the_same_url_keep_separate_offsets() {
        let mut history = ScrollHistory::default();
        history.activate("entry-a", "/home");
        history.save(1_200.0);

        history.push_entry(1_200.0, "entry-b", "/home");
        history.save(400.0);

        let request = history.pop_to(400.0, "entry-a", "/home");
        assert_eq!(request.target, 1_200.0);
        assert_eq!(history.recall("entry-a"), Some(1_200.0));
        assert_eq!(history.recall("entry-b"), Some(400.0));
    }

    #[test]
    fn a_fragment_entry_is_its_own_key_at_the_same_path() {
        let mut history = ScrollHistory::default();
        history.activate("thread-entry", "/@ada/10");
        history.save(2_400.0);
        history.push_entry(2_400.0, "reply-entry", "/@ada/10#reply");
        history.save(900.0);

        assert_eq!(history.recall("thread-entry"), Some(2_400.0));
        assert_eq!(history.recall("reply-entry"), Some(900.0));
        assert_ne!(
            history.recall("thread-entry"),
            history.recall("reply-entry")
        );
    }

    #[test]
    fn keys_fall_back_to_the_url_when_history_state_has_none() {
        assert_eq!(
            ScrollHistory::entry_key(None, "/home"),
            ScrollHistory::entry_key(Some("  "), "/home")
        );
        assert_eq!(ScrollHistory::entry_key(Some("abc"), "/home"), "abc");
        assert_ne!(
            ScrollHistory::entry_key(Some("abc"), "/home"),
            ScrollHistory::entry_key(Some("def"), "/home")
        );
    }

    #[test]
    fn clamped_saves_during_a_pending_restore_cannot_overwrite_the_saved_offset() {
        let mut history = ScrollHistory::default();
        history.activate("home", "/home");
        history.save(1_000.0);
        history.push_entry(1_000.0, "profile", "/@ada");
        history.save(800.0);

        let request = history.pop_to(800.0, "home", "/home");
        assert_eq!(request.target, 1_000.0);
        assert!(history.is_restoring());

        history.save(0.0);
        assert_eq!(
            history.recall("home"),
            Some(1_000.0),
            "the clamped position painted before content arrived is not the reading position"
        );

        assert!(history.finish_restore(request.token));
        assert!(!history.is_restoring());
        history.save(140.0);
        assert_eq!(history.recall("home"), Some(140.0));
    }

    #[test]
    fn a_new_navigation_cancels_the_restore_and_leaves_no_stale_pending_state() {
        let mut history = ScrollHistory::default();
        history.activate("home", "/home");
        history.save(1_000.0);
        history.push_entry(1_000.0, "profile", "/@ada");
        history.save(800.0);

        let stale = history.pop_to(800.0, "home", "/home");
        history.save(0.0);

        history.push_entry(0.0, "notifications", "/notifications");
        assert!(!history.is_restoring());
        assert_eq!(history.recall("home"), Some(1_000.0));
        assert_eq!(history.recall("profile"), Some(800.0));
        assert!(!history.finish_restore(stale.token));

        history.save(25.0);
        assert_eq!(history.recall("notifications"), Some(25.0));
    }

    #[test]
    fn only_the_current_restore_token_can_finish_a_later_restore() {
        let mut history = ScrollHistory::default();
        history.activate("a", "/a");
        history.save(500.0);
        history.activate("b", "/b");
        let first = history.pop_to(0.0, "a", "/a");
        let second = history.pop_to(0.0, "b", "/b");

        assert!(!history.finish_restore(first.token));
        assert!(history.is_restoring());
        assert!(history.finish_restore(second.token));
    }

    #[test]
    fn the_saved_positions_are_capped_by_evicting_the_oldest_entry() {
        let mut history = ScrollHistory::default();
        history.activate("entry-0", "/0");
        for index in 0..MAX_SAVED_SCROLL_POSITIONS {
            let key = format!("entry-{}", index + 1);
            let url = format!("/{}", index + 1);
            history.push_entry(f64::from(index as u32), key, url);
        }
        history.save(9_999.0);

        assert_eq!(history.recall("entry-0"), None);
        assert!(history.recall("entry-1").is_some());
        assert!(
            history
                .recall(&format!("entry-{MAX_SAVED_SCROLL_POSITIONS}"))
                .is_some()
        );
    }

    #[test]
    fn anchored_positions_survive_back_navigation_and_can_be_reloaded() {
        let mut history = ScrollHistory::default();
        history.activate("feed", "/home");
        history.save_view(
            1_500.0,
            Some(ScrollAnchor {
                id: "01status".to_owned(),
                top: 96.0,
            }),
        );
        history.push_entry(1_500.0, "profile", "/@ada");
        history.save(300.0);

        let request = history.pop_to(300.0, "feed", "/home");
        assert_eq!(request.target, 1_500.0);
        assert_eq!(
            request.anchor,
            Some(ScrollAnchor {
                id: "01status".to_owned(),
                top: 96.0
            })
        );

        let mut reloaded = ScrollHistory::default();
        reloaded.remember("feed", 1_500.0, request.anchor.clone());
        let restored = reloaded.begin_restore("feed", "/home");
        assert_eq!(restored.target, 1_500.0);
        assert_eq!(restored.anchor, request.anchor);
    }
}
