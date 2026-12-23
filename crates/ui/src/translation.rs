//! Browser-local translation preferences, shared by the status bodies and the settings card.
//!
//! Two choices live in this browser and nowhere else: whether posts translate themselves,
//! and which posts the reader asked to see untranslated again. The signals start at their
//! defaults so a server paint never translates anything, and [`install`] fills them in after
//! the client has adopted that paint, so the first hydrated render matches the server.
//!
//! The signals are reference-counted rather than arena-allocated: their lifetime is the
//! document, not the component that happens to read one first.

use std::collections::HashSet;

use leptos::prelude::*;

use self::storage::{browser_language, forget, store, stored};

mod storage;

/// `localStorage` key remembering whether posts translate themselves.
const AUTO_KEY: &str = "nodus.translation.auto";
/// `localStorage` key holding the post ids the reader wants untranslated, one per line.
const ORIGINAL_KEY: &str = "nodus.translation.original";
/// The language translated into when the browser does not name a usable one.
const DEFAULT_TARGET: &str = "en";
/// How many dismissed post ids outlive a reload; the newest entries are kept.
const MAX_DISMISSED: usize = 500;

/// Everything this browser remembers about translation.
///
/// Every field's default is the one a server paint reads: nothing translates itself, no
/// browser language has been named yet, and nothing is held back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Preferences {
    /// Whether posts the reader can translate should translate themselves.
    auto: bool,
    /// The reader's language once the browser has named one; the fallback is
    /// [`DEFAULT_TARGET`].
    target: Option<String>,
    /// Post ids whose reader chose `Show original`, oldest first.
    dismissed: Vec<String>,
}

thread_local! {
    /// The app-lifetime preferences signal. Lazily created at its defaults, which is what
    /// every server paint reads; [`install`] replaces the value once the browser is known.
    static PREFERENCES: ArcRwSignal<Preferences> = ArcRwSignal::new(Preferences::default());
}

fn signal() -> ArcRwSignal<Preferences> {
    PREFERENCES.with(Clone::clone)
}

fn preferences() -> Preferences {
    signal().get()
}

/// Whether posts the reader can translate should translate themselves.
///
/// Reading this inside a reactive scope subscribes that scope to the switch, so a card
/// already on screen picks up a change made in Settings.
pub fn auto_enabled() -> bool {
    preferences().auto
}

/// Switches automatic translation, remembering the choice in this browser.
pub fn set_auto(enabled: bool) {
    let mut next = preferences();
    if next.auto == enabled {
        return;
    }
    next.auto = enabled;
    signal().set(next);
    write_auto(enabled);
}

/// The reader's target language, or `None` until [`install`] has read the browser's own.
///
/// Callers keep their own fallback so a server paint or a test can pass a target without a
/// browser preference existing.
pub fn target_language() -> Option<String> {
    preferences().target
}

/// Whether the reader chose `Show original` for this post.
pub fn is_dismissed(post_id: &str) -> bool {
    let id = post_id.trim();
    !id.is_empty()
        && preferences()
            .dismissed
            .iter()
            .any(|known| known.as_str() == id)
}

/// Remembers that this post stays untranslated across reloads.
pub fn dismiss(post_id: &str) {
    let id = post_id.trim();
    if id.is_empty() {
        return;
    }
    let mut next = preferences();
    let previous = next.dismissed.clone();
    remember_id(&mut next.dismissed, id);
    if next.dismissed == previous {
        return;
    }
    let dismissed = next.dismissed.clone();
    signal().set(next);
    write_dismissed(&dismissed);
}

/// Forgets that this post was kept untranslated, so a manual Translate can stay chosen.
pub fn clear_dismissed(post_id: &str) {
    let id = post_id.trim();
    if id.is_empty() {
        return;
    }
    let mut next = preferences();
    let before = next.dismissed.len();
    next.dismissed.retain(|known| known.as_str() != id);
    if next.dismissed.len() == before {
        return;
    }
    let dismissed = next.dismissed.clone();
    signal().set(next);
    write_dismissed(&dismissed);
}

/// Reads the reader's saved preferences from the browser.
///
/// Called after the first mount: before this the signals hold their defaults, so the
/// hydrated tree matches the server paint and any automatic translation starts reactively
/// once the reader's saved switch is known. There is no browser on the server, so the
/// defaults are already the answer there.
pub fn install() {
    let auto = stored(AUTO_KEY).is_some_and(|value| parse_auto(&value));
    let dismissed = stored(ORIGINAL_KEY).map_or_else(Vec::new, |raw| parse_dismissed(&raw));
    let target = Some(target_from_tag(browser_language().as_deref()));
    signal().set(Preferences {
        auto,
        target,
        dismissed,
    });
}

/// The primary subtag of a browser language tag, when it is a plausible language code.
fn primary_language(tag: &str) -> Option<String> {
    let primary = tag.trim().split(['-', '_']).next()?;
    let valid = (2..=3).contains(&primary.len())
        && primary
            .chars()
            .all(|character| character.is_ascii_alphabetic());
    valid.then(|| primary.to_ascii_lowercase())
}

/// The language to translate into for a browser language tag, falling back to
/// [`DEFAULT_TARGET`].
fn target_from_tag(tag: Option<&str>) -> String {
    tag.and_then(primary_language)
        .unwrap_or_else(|| DEFAULT_TARGET.to_owned())
}

fn parse_auto(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "1" | "on" | "yes"
    )
}

fn serialize_auto(auto: bool) -> &'static str {
    if auto { "true" } else { "false" }
}

/// The post ids in a stored record, deduplicated with the newest occurrence kept last and
/// trimmed to the newest [`MAX_DISMISSED`] entries.
///
/// Read newest first so the cap stops the scan: once [`MAX_DISMISSED`] distinct ids are in
/// hand, every older line is either a duplicate of one of them or one the cap would drop
/// anyway. That keeps a long record from costing a pass over the whole list per line.
fn parse_dismissed(raw: &str) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut newest: Vec<&str> = Vec::new();
    for line in raw.lines().rev() {
        let id = line.trim();
        if id.is_empty() || !seen.insert(id) {
            continue;
        }
        newest.push(id);
        if newest.len() == MAX_DISMISSED {
            break;
        }
    }
    newest.reverse();
    newest.into_iter().map(str::to_owned).collect()
}

fn serialize_dismissed(ids: &[String]) -> String {
    ids.join("\n")
}

/// Appends `id` as the newest entry, dropping the oldest when the cap is exceeded.
fn remember_id(ids: &mut Vec<String>, id: &str) {
    ids.retain(|known| known.as_str() != id);
    ids.push(id.to_owned());
    trim_dismissed(ids);
}

fn trim_dismissed(ids: &mut Vec<String>) {
    let excess = ids.len().saturating_sub(MAX_DISMISSED);
    if excess > 0 {
        ids.drain(..excess);
    }
}

fn write_auto(auto: bool) {
    store(AUTO_KEY, serialize_auto(auto));
}

fn write_dismissed(ids: &[String]) {
    let raw = serialize_dismissed(ids);
    if raw.is_empty() {
        forget(ORIGINAL_KEY);
    } else {
        store(ORIGINAL_KEY, &raw);
    }
}

#[cfg(test)]
mod tests;
