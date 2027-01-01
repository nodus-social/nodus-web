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
