//! Per-status sensitive media reveal state that survives card/body remounts.
//!
//! When a status card or body re-renders (on like/boost/reaction, poll vote, live update,
//! or opening a post's thread), Leptos may remount `StatusBody` or `QuoteCard`. Storing
//! revealed status ids in a bounded browser-local set prevents the media from re-blurring.
//! On SSR (`not(any(target_arch = "wasm32", test))`), reads always return `false` and
//! writes are no-ops so server renders stay pure and stateless across requests.

#[cfg(any(target_arch = "wasm32", test))]
mod store {
    use std::cell::RefCell;
    use std::collections::HashSet;

    const MAX_REVEALED: usize = 1024;

    thread_local! {
        static REVEALED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    }

    pub fn is_revealed(status_id: &str) -> bool {
        if status_id.is_empty() {
            return false;
        }
        REVEALED.with_borrow(|set| set.contains(status_id))
    }

    pub fn reveal(status_id: &str) {
        if status_id.is_empty() {
            return;
        }
        REVEALED.with_borrow_mut(|set| {
            if set.len() >= MAX_REVEALED && !set.contains(status_id) {
                set.clear();
            }
            set.insert(status_id.to_owned());
        });
    }

    pub fn hide(status_id: &str) {
        if status_id.is_empty() {
            return;
        }
        REVEALED.with_borrow_mut(|set| {
            set.remove(status_id);
        });
    }

    #[cfg(test)]
    pub fn clear_for_test() {
        REVEALED.with_borrow_mut(HashSet::clear);
    }
}

/// Whether `status_id` has been revealed by the reader in this browser session.
#[must_use]
pub fn is_revealed(status_id: &str) -> bool {
    #[cfg(any(target_arch = "wasm32", test))]
    {
        store::is_revealed(status_id)
    }
    #[cfg(not(any(target_arch = "wasm32", test)))]
    {
        let _ = status_id;
        false
    }
}

/// Records that the reader chose to show sensitive content for `status_id`.
pub fn reveal(status_id: &str) {
    #[cfg(any(target_arch = "wasm32", test))]
    store::reveal(status_id);
    #[cfg(not(any(target_arch = "wasm32", test)))]
    let _ = status_id;
}

/// Records that the reader chose to hide sensitive content for `status_id`.
pub fn hide(status_id: &str) {
    #[cfg(any(target_arch = "wasm32", test))]
    store::hide(status_id);
    #[cfg(not(any(target_arch = "wasm32", test)))]
    let _ = status_id;
}

/// Clears the revealed set during unit tests.
#[cfg(test)]
pub fn clear_for_test() {
    store::clear_for_test();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_and_hide_track_status_ids_and_ignore_empty() {
        let id = "sensitive-unit-test-1";
        hide(id);
        assert!(!is_revealed(id));
        assert!(!is_revealed(""));

        reveal("");
        assert!(!is_revealed(""));

        reveal(id);
        assert!(is_revealed(id));

        hide(id);
        assert!(!is_revealed(id));
    }
}
