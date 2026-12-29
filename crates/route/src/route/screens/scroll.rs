//! The cursor cell a scroll-triggered page load reads.
//!
//! The observer may fire just after the screen that mounted it is disposed, and writing to
//! a disposed signal panics on the browser. A screen whose page loader reads its cursor from
//! reactive state therefore keeps the cursor in a plain cell, refreshed by an effect while
//! the screen is mounted, and asks for the next page from that cell only.

use std::sync::{Arc, Mutex};

use leptos::prelude::*;

use crate::Alive;

/// Tracks `cursor` in a plain cell, kept in step for as long as the screen is mounted.
pub(super) fn cursor_cell(cursor: Signal<Option<String>>) -> Arc<Mutex<Option<String>>> {
    let next = Arc::new(Mutex::new(None::<String>));
    let held = Arc::clone(&next);
    Effect::new(move |_| {
        let latest = cursor.get();
        held.lock().expect("cursor cell").clone_from(&latest);
    });
    next
}

/// Asks `load` for the page after the held cursor, unless the screen has been disposed.
pub(super) fn ask(
    alive: Alive,
    next: &Arc<Mutex<Option<String>>>,
    load: Callback<Option<String>>,
) -> Callback<()> {
    let next = Arc::clone(next);
    Callback::new(move |()| {
        alive.if_alive(|| {
            if let Some(after) = next.lock().expect("cursor cell").clone() {
                load.run(Some(after));
            }
        });
    })
}

/// Captures `(scroll_y, scroll_height)` before prepending newly backfilled items so the
/// viewport can stay anchored on what the reader is currently viewing.
#[cfg(target_arch = "wasm32")]
pub(super) fn capture_anchor() -> Option<(f64, f64)> {
    let win = window();
    let scroll_y = win.scroll_y().ok()?;
    if scroll_y <= 150.0 {
        return None;
    }
    let height = f64::from(win.document()?.document_element()?.scroll_height());
    Some((scroll_y, height))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn capture_anchor() -> Option<(f64, f64)> {
    None
}

/// Adjusts vertical scroll after a prepended render so the visible content stays put.
#[cfg(target_arch = "wasm32")]
pub(super) fn compensate(anchor: Option<(f64, f64)>) {
    let Some((_, before_height)) = anchor else {
        return;
    };
    request_animation_frame(move || {
        let win = window();
        if let Some(element) = win.document().and_then(|doc| doc.document_element()) {
            let delta = f64::from(element.scroll_height()) - before_height;
            if delta.abs() > 1.0 {
                win.scroll_by_with_x_and_y(0.0, delta);
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn compensate(_anchor: Option<(f64, f64)>) {}
