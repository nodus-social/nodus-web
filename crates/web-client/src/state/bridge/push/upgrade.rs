//! Tab-scoped memory of a push-scope upgrade.
//!
//! The OAuth redirect leaves this document and comes back through `/oauth/callback`, so
//! the reason an attempt ended has to survive that round trip. `sessionStorage` is the
//! right lifetime: one tab, one upgrade, gone when the tab closes. The attempt marker is
//! deliberately kept until the card reads a working push state, so a host that still does
//! not grant `push` cannot bounce the tab between settings and its consent screen.

use web_sys::Storage;

/// Set once this tab has started an upgrade, until a push state read succeeds.
const ATTEMPT_KEY: &str = "nodus-push-upgrade/1";

/// The one-shot explanation a callback left for the settings card.
const NOTICE_KEY: &str = "nodus-push-upgrade/notice/1";

fn storage() -> Option<Storage> {
    web_sys::window()?.session_storage().ok().flatten()
}

/// Records that this tab already started an upgrade, so a return without a new grant
/// offers the card's action instead of navigating away again.
pub(crate) fn mark_upgrade_attempt() {
    if let Some(storage) = storage() {
        let _ = storage.set_item(ATTEMPT_KEY, "1");
    }
}

/// Whether this tab has already made an upgrade attempt.
pub(crate) fn upgrade_attempted() -> bool {
    storage().is_some_and(|storage| {
        storage
            .get_item(ATTEMPT_KEY)
            .ok()
            .flatten()
            .is_some_and(|value| value == "1")
    })
}

/// Remembers why an attempt failed and marks the tab as attempted.
pub(crate) fn record_upgrade_failure(message: &str) {
    mark_upgrade_attempt();
    if let Some(storage) = storage() {
        let _ = storage.set_item(NOTICE_KEY, message);
    }
}

/// Takes the notice a previous attempt left, removing it so it is shown once.
pub(crate) fn take_upgrade_notice() -> Option<String> {
    let storage = storage()?;
    let notice = storage.get_item(NOTICE_KEY).ok().flatten();
    let _ = storage.remove_item(NOTICE_KEY);
    notice.filter(|notice| !notice.trim().is_empty())
}

/// Forgets the attempt and any notice after a push state read succeeds.
pub(crate) fn clear_upgrade_attempt() {
    if let Some(storage) = storage() {
        let _ = storage.remove_item(ATTEMPT_KEY);
        let _ = storage.remove_item(NOTICE_KEY);
    }
}
