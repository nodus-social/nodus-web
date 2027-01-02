//! Pure merge rules for lists that grow from pagination and live updates.
//!
//! Both the screens and the bridge use these rules: a status already on screen is updated in
//! place instead of inserted twice, an older page goes in front of the replies already held,
//! and a live update only joins a thread it actually belongs to.

use nodus_client_core::model::Status;

/// Merges `incoming` into `existing`, updating matching ids in place and appending new ones.
///
/// Returns `true` when a row was changed or appended. The order of the rows already held is
/// kept: a backfilled status is older than what a profile's first page shows, so appending it
/// puts it at the older end rather than at the top.
pub fn append_unique_statuses(
    existing: &mut Vec<Status>,
    incoming: impl IntoIterator<Item = Status>,
) -> bool {
    let mut changed = false;
    for status in incoming {
        if let Some(held) = existing.iter_mut().find(|held| held.id == status.id) {
            if *held != status {
                *held = status;
                changed = true;
            }
        } else {
            existing.push(status);
            changed = true;
        }
    }
    changed
}

/// Merges `incoming` into `existing`, updating matching ids in place and sorting newest first
/// by instant (`created_at DESC`, parsed with fractional seconds/offsets) and `id DESC`.
///
/// Returns `true` only when a row was added, modified, or reordered, so callers can skip
/// redundant reactive updates and avoid unnecessary layout shifts.
pub fn merge_newest_statuses(
    existing: &mut Vec<Status>,
    incoming: impl IntoIterator<Item = Status>,
) -> bool {
    let mut changed = append_unique_statuses(existing, incoming);
    let key = |status: &Status| {
        (
            nodus_ui::unix_millis(&status.created_at).unwrap_or(0),
            status.id.clone(),
        )
    };
    let was_sorted = existing
        .windows(2)
        .all(|pair| key(&pair[0]) >= key(&pair[1]));
    if !was_sorted {
        existing.sort_by_key(|status| std::cmp::Reverse(key(status)));
        changed = true;
    }
    changed
}

/// Puts an older page's statuses in front of `existing`, dropping ids already held.
///
/// A thread's pages arrive newest window first and older windows after it, so an older page
/// belongs before the replies already painted. The oldest-first order inside `older` is kept,
/// and a row already held from a live update is moved to its older position rather than
/// being left in the newest window.
pub fn prepend_older_statuses(existing: &mut Vec<Status>, older: Vec<Status>) -> bool {
    let mut front = Vec::new();
    for status in older {
        if let Some(index) = existing.iter().position(|held| held.id == status.id) {
            existing.remove(index);
        }
        if !front.iter().any(|held: &Status| held.id == status.id) {
            front.push(status);
        }
    }
    if front.is_empty() {
        return false;
    }
    front.extend(std::mem::take(existing));
    *existing = front;
    true
}

/// The cursor a page read leaves behind.
///
/// An empty page while the origin is still pending keeps the cursor that asked for it, so a
/// later retry asks the same question once the background walk has stored more rows. Every
/// other answer takes the origin's next cursor, `None` included.
#[must_use]
pub fn cursor_after_page(
    previous: Option<String>,
    next: Option<String>,
    _empty: bool,
    pending: bool,
) -> Option<String> {
    if pending && next.is_none() {
        previous
    } else {
        next
    }
}

/// Whether a live update names the account whose profile is open.
#[must_use]
pub fn authored_by(status: &Status, account_id: &str) -> bool {
    status.account.id == account_id
}

/// Applies one live `update` to the open thread, when it belongs to it.
///
/// A status belongs when it is the focal post, an ancestor already in the chain or a reply
/// already shown (an edit or a count change), a reply to the focal post or to a shown reply,
/// or a parent of the focal post or of a shown ancestor (a backfilled link in the chain).
/// Anything else is not this thread's and returns `false`.
pub fn apply_thread_update(
    focal: &mut Option<Status>,
    ancestors: &mut Vec<Status>,
    replies: &mut Vec<Status>,
    incoming: Status,
) -> bool {
    let Some(focused) = focal.as_mut() else {
        return false;
    };
    if incoming.id == focused.id {
        *focused = incoming;
        return true;
    }
    if let Some(held) = ancestors.iter_mut().find(|held| held.id == incoming.id) {
        *held = incoming;
        return true;
    }
    if let Some(held) = replies.iter_mut().find(|held| held.id == incoming.id) {
        *held = incoming;
        return true;
    }
    if let Some(parent) = incoming.in_reply_to_id.as_deref()
        && (parent == focused.id || replies.iter().any(|reply| reply.id == parent))
    {
        append_unique_statuses(replies, [incoming]);
        return true;
    }
    if focused.in_reply_to_id.as_deref() == Some(incoming.id.as_str()) {
        ancestors.push(incoming);
        return true;
    }
    if let Some(index) = ancestors
        .iter()
        .position(|ancestor| ancestor.in_reply_to_id.as_deref() == Some(incoming.id.as_str()))
    {
        ancestors.insert(index, incoming);
        return true;
    }
    false
}

/// Maximum number of automatic backfill poll attempts before stopping.
///
/// Large enough to keep a multi-thousand-post backfill resuming in the background while
/// the reader scrolls, instead of ending the poll after a few seconds.
pub const MAX_BACKFILL_POLL_ATTEMPTS: u32 = 60;

/// Delay in milliseconds for backfill poll `attempt` (0-indexed).
///
/// Uses capped exponential backoff (`1500ms`, `3000ms`, `6000ms`, `10000ms`) and keeps
/// polling while the server reports pending work even after items have arrived. Returns
/// `None` once `MAX_BACKFILL_POLL_ATTEMPTS` is reached. The `has_items` parameter is kept
/// for source compatibility; pending work with rows still needs polling so a saved cursor
/// can resume.
#[must_use]
pub fn next_backfill_poll_ms(attempt: u32, _has_items: bool) -> Option<u32> {
    if attempt >= MAX_BACKFILL_POLL_ATTEMPTS {
        return None;
    }
    Some(match attempt {
        0 => 1_500,
        1 => 3_000,
        2 => 6_000,
        _ => 10_000,
    })
}

#[cfg(test)]
mod tests;
