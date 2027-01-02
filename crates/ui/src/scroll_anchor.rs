//! Keeping the reader's place when keyed status lists change above the viewport.
//!
//! A timeline can gain rows at its head while the reader is deep in it: a live post on a
//! profile, a refreshed first page, pinned posts arriving above the regular list, or an
//! older reply page prepended to a thread. The browser's own scroll anchoring is kept on,
//! but it is not available in every engine and a status card's `contain: layout style`
//! makes each row its own layout box. This module captures the first visible
//! `[data-status-id]` row and its viewport offset before the DOM updates, then applies the
//! layout delta after the next frame so that same row stays where the reader saw it.
//!
//! The browser code exists only on `wasm32`. On the server the helpers are inert so the
//! same page components render normally.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast as _;

/// The distance from the top at which anchoring starts. Near the top the reader expects
/// newly arrived rows to be visible, so the list is left alone.
pub const TOP_GUARD: f64 = 150.0;

/// Layout changes smaller than this are not worth a scroll adjustment.
const EPSILON: f64 = 0.5;

/// Frames to keep checking while the new layout (including late media sizes) settles.
#[cfg(target_arch = "wasm32")]
const MAX_SETTLE_FRAMES: u8 = 18;

/// Whether a scroll offset is far enough down to anchor.
#[must_use]
pub fn should_anchor(scroll_y: f64) -> bool {
    scroll_y.is_finite() && scroll_y > TOP_GUARD
}

/// The scroll adjustment that keeps a row at `anchor_top` when it now sits at `current_top`.
///
/// Returns `None` when the row has not moved, or when the reader has scrolled since the
/// snapshot was taken (so the update must not fight their movement).
#[must_use]
pub fn correction(
    anchor_top: f64,
    current_top: f64,
    captured_scroll_y: f64,
    current_scroll_y: f64,
) -> Option<f64> {
    let delta = current_top - anchor_top;
    if !delta.is_finite() || delta.abs() < EPSILON {
        return None;
    }
    if !captured_scroll_y.is_finite() || !current_scroll_y.is_finite() {
        return None;
    }
    if (current_scroll_y - captured_scroll_y).abs() > 1.5 {
        return None;
    }
    Some(delta)
}

/// Preserves the viewport position when a list value actually changes.
///
/// Call this from the `Memo` that feeds a keyed list: the memo recomputes before the list
/// reconciles its rows, so capturing here still sees the old layout and the scheduled
/// frame runs after the new rows are in the DOM.
pub fn preserve_on_change<T: PartialEq>(previous: Option<&T>, next: &T) -> bool {
    let changed = previous.is_some_and(|previous| previous != next);
    if changed {
        preserve_after_layout();
    }
    changed
}

/// Captures the current anchor, if there is one, and schedules the post-layout correction.
pub fn preserve_after_layout() {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(captured) = capture() {
            leptos::task::spawn_local(settle(captured));
        }
    }
}

#[cfg(target_arch = "wasm32")]
struct Captured {
    id: String,
    element: web_sys::Element,
    top: f64,
    scroll_y: f64,
}

#[cfg(target_arch = "wasm32")]
fn capture() -> Option<Captured> {
    let window = web_sys::window()?;
    let scroll_y = window.scroll_y().ok()?;
    if !should_anchor(scroll_y) {
        return None;
    }
    let viewport_bottom = window.inner_height().ok()?.as_f64()?;
    let document = window.document()?;
    let root = document
        .get_element_by_id("main")
        .or_else(|| document.document_element())?;
    let nodes = root.query_selector_all("[data-status-id]").ok()?;
    for index in 0..nodes.length() {
        let Some(element) = nodes
            .item(index)
            .and_then(|node| node.dyn_into::<web_sys::Element>().ok())
        else {
            continue;
        };
        let rect = element.get_bounding_client_rect();
        if rect.bottom() > 0.0 && rect.top() < viewport_bottom {
            let id = element.get_attribute("data-status-id")?;
            return Some(Captured {
                id,
                element,
                top: rect.top(),
                scroll_y,
            });
        }
    }
    None
}

#[cfg(target_arch = "wasm32")]
async fn settle(captured: Captured) {
    let mut expected_scroll = captured.scroll_y;
    for frame in 0..MAX_SETTLE_FRAMES {
        crate::script::next_frame().await;
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(element) = find_anchor(&captured) else {
            return;
        };
        let current_top = element.get_bounding_client_rect().top();
        let current_scroll = window.scroll_y().unwrap_or(0.0);
        if frame == 0 {
            let Some(delta) =
                correction(captured.top, current_top, captured.scroll_y, current_scroll)
            else {
                return;
            };
            window.scroll_by_with_x_and_y(0.0, delta);
            expected_scroll = current_scroll + delta;
            continue;
        }
        let delta = current_top - captured.top;
        if !delta.is_finite() {
            return;
        }
        if (current_scroll - expected_scroll).abs() > 1.5 {
            return;
        }
        if delta.abs() < EPSILON {
            continue;
        }
        window.scroll_by_with_x_and_y(0.0, delta);
        expected_scroll = current_scroll + delta;
    }
}

#[cfg(target_arch = "wasm32")]
fn find_anchor(captured: &Captured) -> Option<web_sys::Element> {
    if captured.element.is_connected() {
        return Some(captured.element.clone());
    }
    let document = web_sys::window()?.document()?;
    let root = document
        .get_element_by_id("main")
        .or_else(|| document.document_element())?;
    let nodes = root.query_selector_all("[data-status-id]").ok()?;
    for index in 0..nodes.length() {
        let Some(element) = nodes
            .item(index)
            .and_then(|node| node.dyn_into::<web_sys::Element>().ok())
        else {
            continue;
        };
        if element.get_attribute("data-status-id").as_deref() == Some(captured.id.as_str()) {
            return Some(element);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{correction, preserve_on_change, should_anchor};

    #[test]
    fn anchoring_starts_below_the_top_guard() {
        assert!(!should_anchor(0.0));
        assert!(!should_anchor(super::TOP_GUARD));
        assert!(should_anchor(super::TOP_GUARD + 1.0));
        assert!(!should_anchor(f64::NAN));
    }

    #[test]
    fn rows_pushed_down_are_scrolled_back_into_place() {
        assert_eq!(
            correction(120.0, 320.0, 800.0, 800.0),
            Some(200.0),
            "content inserted above moved the row down 200px, so the page scrolls down 200px"
        );
        assert_eq!(
            correction(120.0, 40.0, 800.0, 800.0),
            Some(-80.0),
            "content removed above pulls the row up, so the page scrolls back up"
        );
    }

    #[test]
    fn an_already_anchored_row_needs_no_adjustment() {
        assert_eq!(correction(120.0, 120.0, 800.0, 800.0), None);
        assert_eq!(correction(120.0, 120.4, 800.0, 800.0), None);
    }

    #[test]
    fn a_reader_scroll_since_capture_is_not_fought() {
        assert_eq!(
            correction(120.0, 300.0, 800.0, 1_000.0),
            None,
            "the viewport moved after the snapshot was taken"
        );
    }

    #[test]
    fn only_a_changed_list_value_triggers_preservation() {
        let first = vec!["a", "b"];
        let same = vec!["a", "b"];
        let changed = vec!["c", "a", "b"];

        assert!(!preserve_on_change(None, &first));
        assert!(!preserve_on_change(Some(&first), &same));
        assert!(preserve_on_change(Some(&first), &changed));
    }
}
