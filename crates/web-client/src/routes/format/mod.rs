//! Small formatting helpers shared by the views.
//!
//! Shared rather than copied because a second copy is how "3h" and "3 h" end up
//! side by side in the same list.

mod plain_text;
pub use plain_text::plain_text;

/// A coarse, honest age: exact timestamps are one click away at the instance.
///
/// Parsing is deliberately shallow: the server sends RFC 3339, the browser clock is
/// the user's, and a wrong-by-seconds age is harmless while a panicking parse is not.
#[must_use]
pub fn relative_time(rfc3339: &str) -> String {
    nodus_ui::relative_age(rfc3339, js_sys::Date::now())
}

/// Starts the shared ticker that keeps every `[data-relative-age]` stamp current.
///
/// The server paints and the first client render use the age at that instant; without a
/// tick an open timeline would keep saying "now" or "3h" forever. Elements mark their
/// RFC 3339 timestamp as `data-created-at`, and an optional `data-age-prefix` keeps static
/// words such as "alice boosted " in front of the refreshed value.
#[cfg(target_arch = "wasm32")]
pub fn install_age_ticker() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    leptos::task::spawn_local(async move {
        refresh_relative_ages();
        loop {
            gloo_timers::future::TimeoutFuture::new(15_000).await;
            refresh_relative_ages();
        }
    });
}

/// No-op outside the browser.
#[cfg(not(target_arch = "wasm32"))]
pub fn install_age_ticker() {}

/// Rewrites every marked relative-age element from the current browser clock.
#[cfg(target_arch = "wasm32")]
pub fn refresh_relative_ages() {
    use wasm_bindgen::JsCast as _;

    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let Ok(nodes) = document.query_selector_all("[data-relative-age]") else {
        return;
    };
    for index in 0..nodes.length() {
        let Some(node) = nodes.item(index) else {
            continue;
        };
        let Ok(element) = node.dyn_into::<web_sys::Element>() else {
            continue;
        };
        let Some(created_at) = element.get_attribute("data-created-at") else {
            continue;
        };
        let prefix = element.get_attribute("data-age-prefix").unwrap_or_default();
        let age = relative_time(&created_at);
        let text = if prefix.is_empty() {
            age
        } else {
            format!("{prefix}{age}")
        };
        element.set_text_content(Some(&text));
    }
}
