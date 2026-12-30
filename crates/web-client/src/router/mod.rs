//! Hand-written routing: a handful of screens, so no router dependency.
//!
//! `leptos_router` is not a dependency of this crate and three routes do not justify
//! it: the current route is one `RwSignal`, links push a history entry, and a
//! `popstate` listener (the back/forward buttons) re-reads the address bar.
//!
//! [`Route`] and its path arithmetic live in `crate::shared::router`, because both paints
//! name the same screens; this module is the half that needs a `window`. The path is the
//! only source of truth. Unknown paths render the home timeline, which is what a static
//! host serving `index.html` for every URL will produce anyway.

use std::cell::RefCell;
use std::collections::HashMap;

use leptos::ev::MouseEvent;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

// Named by the staff doors in `app`, which only exist in a moderator build.
#[cfg(feature = "admin")]
pub use crate::shared::router::{ADMIN_DEFAULT, MODERATION_DEFAULT};

pub use crate::shared::router::{Route, SECTION_DEFAULT};

/// The click listener's closure type, named once so the `thread_local!` stays readable.
type LinkHandler = wasm_bindgen::closure::Closure<dyn FnMut(web_sys::MouseEvent)>;

pub use nodus_ui::links::REPLY_HASH;

mod prefetch;

thread_local! {
    /// The current route; created on first read from the address bar.
    static ROUTE: RefCell<Option<RwSignal<Route>>> = const { RefCell::new(None) };
    /// Sequence counter cancelling stale in-flight navigation prefetches.
    static NAV_SEQ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Counts Reply actions so a composer already on screen can act again even when the
    /// route and address bar did not change.
    static REPLY_INTENT: RefCell<Option<RwSignal<u64>>> = const { RefCell::new(None) };
    /// The `popstate` listener, kept alive for the life of the page.
    static POPSTATE: RefCell<Option<WindowListenerHandle>> = const { RefCell::new(None) };
    /// The delegated link listener, kept alive for the life of the page.
    static LINKS: RefCell<Option<LinkHandler>> = const { RefCell::new(None) };
    /// The passive scroll listener, kept alive for the life of the page.
    static SCROLL_LISTENER: RefCell<Option<WindowListenerHandle>> = const { RefCell::new(None) };
    /// The most recently active URL, used to associate scroll offsets before navigation/popstate.
    static LAST_URL: RefCell<String> = const { RefCell::new(String::new()) };
    /// Saved vertical scroll offsets per URL for Back/Forward restoration (capped at 128).
    static SCROLL_POSITIONS: RefCell<HashMap<String, f64>> = RefCell::new(HashMap::new());
}

const MAX_SAVED_SCROLL_POSITIONS: usize = 128;

fn save_scroll_for_current() {
    let url = LAST_URL.with_borrow(|s| s.clone());
    if url.is_empty() {
        return;
    }
    if let Some(window) = web_sys::window() {
        if let Ok(y) = window.scroll_y() {
            SCROLL_POSITIONS.with_borrow_mut(|map| {
                if map.len() >= MAX_SAVED_SCROLL_POSITIONS && !map.contains_key(&url) {
                    if let Some(key) = map.keys().next().cloned() {
                        map.remove(&key);
                    }
                }
                map.insert(url, y.max(0.0));
            });
        }
    }
}

fn restore_scroll_for(url: &str) {
    let target_y = SCROLL_POSITIONS
        .with_borrow(|map| map.get(url).copied())
        .unwrap_or(0.0);
    if target_y <= 0.0 {
        return;
    }
    let Some(window) = web_sys::window() else {
        return;
    };
    let attempt = move |allow_retry: bool| {
        if let Some(window) = web_sys::window() {
            window.scroll_to_with_x_and_y(0.0, target_y);
            if allow_retry {
                let needs_retry = window
                    .document()
                    .and_then(|doc| doc.document_element())
                    .zip(window.inner_height().ok().and_then(|v| v.as_f64()))
                    .is_some_and(|(el, vh)| f64::from(el.scroll_height()) < target_y + vh);
                if needs_retry {
                    request_animation_frame(move || {
                        if let Some(w) = web_sys::window() {
                            w.scroll_to_with_x_and_y(0.0, target_y);
                        }
                    });
                }
            }
        }
    };
    let _ = window;
    request_animation_frame(move || attempt(true));
}

/// The current route, initialised from `window.location.pathname`.
pub fn route() -> RwSignal<Route> {
    ROUTE.with_borrow_mut(|slot| {
        *slot.get_or_insert_with(|| RwSignal::new(Route::from_path(&current_pathname())))
    })
}

/// Starts following the back/forward buttons. Idempotent.
pub fn install() {
    REPLY_INTENT.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(RwSignal::new(0));
        }
    });
    if let Some(window) = web_sys::window() {
        if let Ok(history) = window.history() {
            let _ = js_sys::Reflect::set(&history, &"scrollRestoration".into(), &"manual".into());
        }
    }
    if let Some(url) = current_url() {
        LAST_URL.with_borrow_mut(|slot| *slot = url);
    }
    SCROLL_LISTENER.with_borrow_mut(|slot| {
        if slot.is_some() {
            return;
        }
        *slot = Some(window_event_listener_untyped("scroll", |_| {
            save_scroll_for_current();
        }));
    });
    POPSTATE.with_borrow_mut(|slot| {
        if slot.is_some() {
            return;
        }
        *slot = Some(window_event_listener_untyped("popstate", |_| {
            NAV_SEQ.with(|seq| seq.set(seq.get().wrapping_add(1)));
            let url = current_url().unwrap_or_else(current_pathname);
            LAST_URL.with_borrow_mut(|slot| slot.clone_from(&url));
            route().set(Route::from_path(&current_pathname()));
            restore_scroll_for(&url);
            if location_hash_is(REPLY_HASH) {
                reply_intent().update(|count| *count += 1);
            }
        }));
    });
    install_links();
}

/// Intercepts clicks on any in-app anchor, wherever it was written.
///
/// One delegated listener rather than an `on:click` on every link: a link rendered by a
/// card, a profile row or the composer behaves the same, and a new screen cannot forget
/// the handler and silently fall back to a full document load — which threw away SDK
/// state and looked like the server had rendered the page.
fn install_links() {
    LINKS.with_borrow_mut(|slot| {
        if slot.is_some() {
            return;
        }
        let handler = LinkHandler::new(|event: web_sys::MouseEvent| {
            if event.default_prevented()
                || !is_plain_click(
                    event.button(),
                    event.meta_key(),
                    event.ctrl_key(),
                    event.shift_key(),
                    event.alt_key(),
                )
            {
                return;
            }
            let Some(target) = event.target() else {
                return;
            };
            let element = match target.clone().dyn_into::<web_sys::Element>() {
                Ok(el) => el,
                Err(_) => match target
                    .dyn_into::<web_sys::Node>()
                    .ok()
                    .and_then(|node| node.parent_element())
                {
                    Some(el) => el,
                    None => return,
                },
            };
            let Ok(Some(anchor)) = element.closest("a") else {
                return;
            };
            let Some(href) = anchor.get_attribute("href") else {
                return;
            };
            if !should_route(
                &href,
                anchor.has_attribute("download"),
                anchor.get_attribute("target").as_deref(),
            ) {
                return;
            }
            event.prevent_default();
            navigate_href(&href);
        });
        if let Some(document) = web_sys::window().and_then(|window| window.document()) {
            let callback: &js_sys::Function = wasm_bindgen::JsCast::unchecked_ref(handler.as_ref());
            let _ = document.add_event_listener_with_callback("click", callback);
        }
        *slot = Some(handler);
    });
}

/// Whether `path` is a screen this app renders.
///
/// `/auth` and `/auth/…` are the instance's own server-rendered sign-in and two-factor
/// pages, `/s/…` is the server-rendered shared-post page, and `/api`, `/healthz` and
/// `/readyz` are the instance's API and probes. All of them must be left to the browser:
/// the route table does not name them, so routing one would fall through to `/home`.
fn is_internal(path: &str) -> bool {
    path.starts_with('/')
        && !path.starts_with("//")
        && path != "/auth"
        && !path.starts_with("/auth/")
        && !path.starts_with("/api")
        && !path.starts_with("/s/")
        && !path.starts_with("/healthz")
        && !path.starts_with("/readyz")
}

/// Whether a click on a link with this `href` and these attributes belongs to the SPA.
///
/// The path is checked without its query string or fragment. A `download` link and a
/// `target` other than this browsing context (`_self`, or no target at all) ask the browser
/// for a file or another tab, which a history push cannot provide.
fn should_route(href: &str, download: bool, target: Option<&str>) -> bool {
    let path = href.split(['?', '#']).next().unwrap_or_default();
    is_internal(path)
        && !download
        && target.is_none_or(|target| target.is_empty() || target == "_self")
}

/// Whether a click is an unmodified primary-button press.
///
/// A modified or non-primary click is the browser's: the `href` is real, so
/// <kbd>ctrl</kbd>/<kbd>cmd</kbd>-click, middle-click and "open in new tab" must keep
/// working.
fn is_plain_click(button: i16, meta: bool, ctrl: bool, shift: bool, alt: bool) -> bool {
    button == 0 && !meta && !ctrl && !shift && !alt
}

/// Navigates to `to`, pushing a history entry so the URL and the back button work.
///
/// Re-navigating to the screen already on display is a no-op. Without this, clicking the
/// current tab stacks a second identical history entry, and the Back button then appears
/// to do nothing — it pops to the same URL, and the same screen renders again.
pub fn navigate(to: Route) {
    let url = to.path();
    navigate_to(to, &url);
}

/// Navigates to an internal link `href`, preserving query string and fragment.
pub fn navigate_href(href: &str) {
    let (to, url) = Route::parse_href(href);
    navigate_to(to, &url);
}

/// Opens `path`'s thread at its reply composer.
///
/// The fragment is what a copy, reload or new tab lands on; the intent counter is what
/// reaches a composer that is already mounted when Reply is clicked again on the same
/// thread. That case must not push a duplicate history entry or scroll to the top: the
/// composer is at the bottom, and the reader asked for it, not for the thread header.
pub fn navigate_reply(path: &str) {
    let href = reply_href(path);
    let (to, url) = Route::parse_href(&href);
    reply_intent().update(|count| *count += 1);
    let current = route();
    if current.get_untracked() == to {
        if current_url().is_some_and(|here| here != url)
            && let Some(window) = web_sys::window()
            && let Ok(history) = window.history()
        {
            let _ = history.push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&url));
        }
        return;
    }
    navigate_to(to, &url);
}

/// A reactive count that changes whenever a Reply action asks the composer to focus.
///
/// The thread screen holds this signal in an effect beside its composer, so a second click
/// on the same thread still scrolls and focuses even though the route value is unchanged.
pub fn reply_focus_intent() -> ReadSignal<u64> {
    reply_intent().read_only()
}

/// Whether the address bar's current fragment names `name`, without its leading `#`.
#[must_use]
pub fn location_hash_is(name: &str) -> bool {
    web_sys::window()
        .and_then(|window| window.location().hash().ok())
        .is_some_and(|hash| hash.trim_start_matches('#') == name)
}

fn reply_href(path: &str) -> String {
    let base = path.split('#').next().unwrap_or(path);
    format!("{base}#{REPLY_HASH}")
}

fn reply_intent() -> RwSignal<u64> {
    REPLY_INTENT.with_borrow_mut(|slot| *slot.get_or_insert_with(|| RwSignal::new(0)))
}

fn commit_navigate(to: Route, url: &str) {
    let current = route();
    save_scroll_for_current();
    if let Some(window) = web_sys::window() {
        if let Ok(history) = window.history() {
            let _ = history.push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(url));
        }
        // A new screen starts at its top: keeping the previous offset left the reader
        // halfway down a page they had not seen yet.
        window.scroll_to_with_x_and_y(0.0, 0.0);
    }
    LAST_URL.with_borrow_mut(|slot| slot.clear());
    LAST_URL.with_borrow_mut(|slot| slot.push_str(url));
    current.set(to);
    crate::ui::toast::dismiss();
    crate::state::epoch::bump();
}

fn navigate_to(to: Route, url: &str) {
    let current = route();
    let unchanged = current.get_untracked() == to && current_url().is_some_and(|here| here == url);
    if unchanged {
        return;
    }
    let seq = NAV_SEQ.with(|cell| {
        let next = cell.get().wrapping_add(1);
        cell.set(next);
        next
    });
    if prefetch::is_core_ready(&to) {
        commit_navigate(to, url);
        return;
    }
    let url = url.to_owned();
    leptos::task::spawn_local(async move {
        prefetch::prefetch_core(&to).await;
        if NAV_SEQ.with(std::cell::Cell::get) == seq {
            commit_navigate(to, &url);
        }
    });
}

fn current_url() -> Option<String> {
    let location = web_sys::window()?.location();
    let pathname = location.pathname().ok()?;
    let search = location.search().unwrap_or_default();
    let hash = location.hash().unwrap_or_default();
    Some(format!("{pathname}{search}{hash}"))
}

/// Click handler for internal links: keeps the SPA and the address bar in step.
///
/// The href is the link's own address, so the handle form a card wrote
/// (`/@name@server/{id}`) stays in the bar instead of being rewritten to a canonical
/// `/status/...` route path.
///
/// `event` is taken by value because that is what Leptos hands a listener; a
/// borrow would add `&` at every call site and buy nothing.
///
/// A modified or non-primary click is left alone. The `href` is real, so
/// <kbd>ctrl</kbd>/<kbd>cmd</kbd>-click, middle-click and "open in new tab" must do what
/// the browser does with it — swallowing those is how a single-page app quietly stops
/// supporting the one thing people do to links they want to keep.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos listeners receive the event by value"
)]
pub fn link(event: MouseEvent, href: &str) {
    if !is_plain_click(
        event.button(),
        event.meta_key(),
        event.ctrl_key(),
        event.shift_key(),
        event.alt_key(),
    ) {
        return;
    }
    event.prevent_default();
    navigate_href(href);
}

/// The address bar's pathname, or the empty string when there is no `window`.
fn current_pathname() -> String {
    web_sys::window().map_or_else(String::new, |window| {
        window.location().pathname().unwrap_or_default()
    })
}

/// One value from the address bar's query string.
///
/// Read once by a screen that can be arrived at with a question already asked — a mention
/// chip links to `/search?q=%40ada`, and an empty search box would throw the question
/// away. Percent escapes are decoded for `%`, `#`, `@` and spaces, which is what a chip and
/// a keyboard produce; anything else is left as written rather than guessed at.
#[must_use]
pub fn query_param(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    crate::shared::router::parse_query_param(&search, name)
}

#[cfg(test)]
mod tests {
    use super::{is_internal, is_plain_click, reply_href, should_route};

    #[test]
    fn the_instances_auth_pages_are_left_to_the_browser() {
        assert!(!is_internal("/auth"));
        assert!(!is_internal("/auth/2fa"));
        assert!(!is_internal("/auth/login"));
        assert!(!should_route("/auth/2fa", false, None));
        // The exclusion is `/auth` itself or below it, not every path starting with the
        // word: a screen whose name merely starts with `auth` is still the app's.
        assert!(is_internal("/authors"));
    }

    #[test]
    fn server_rendered_api_and_off_origin_paths_are_left_to_the_browser() {
        for path in [
            "/api/v1/meta",
            "/s/abc",
            "/healthz",
            "/readyz",
            "//evil.example/home",
            "https://example.com/home",
        ] {
            assert!(!is_internal(path), "{path} is not internal");
        }
        for path in ["/home", "/settings/two-factor", "/@ada", "/oauth/callback"] {
            assert!(is_internal(path), "{path} is internal");
        }
    }

    #[test]
    fn downloads_and_other_browsing_contexts_are_left_to_the_browser() {
        assert!(!should_route("/settings/export", true, None));
        assert!(!should_route("/settings/export", true, Some("_self")));
        assert!(!should_route("/home", false, Some("_blank")));
        assert!(!should_route("/home", false, Some("named-window")));
        assert!(should_route("/home", false, None));
        assert!(should_route("/home", false, Some("")));
        assert!(should_route("/home", false, Some("_self")));
    }

    #[test]
    fn a_query_or_fragment_does_not_hide_an_excluded_path() {
        assert!(!should_route("/auth/2fa?from=settings", false, None));
        assert!(!should_route("/auth/login#code", false, None));
        assert!(should_route("/search?q=%23rust", false, None));
        assert!(should_route("/settings/two-factor#security", false, None));
    }

    #[test]
    fn a_reply_address_targets_the_composer_fragment() {
        assert_eq!(reply_href("/@ada/100"), "/@ada/100#reply");
        assert_eq!(reply_href("/@ada/100#reply"), "/@ada/100#reply");
        assert_eq!(
            reply_href("/status/100?tab=1#top"),
            "/status/100?tab=1#reply"
        );
    }

    #[test]
    fn modified_and_non_primary_clicks_are_left_to_the_browser() {
        assert!(is_plain_click(0, false, false, false, false));
        assert!(!is_plain_click(1, false, false, false, false));
        assert!(!is_plain_click(2, false, false, false, false));
        assert!(!is_plain_click(0, true, false, false, false));
        assert!(!is_plain_click(0, false, true, false, false));
        assert!(!is_plain_click(0, false, false, true, false));
        assert!(!is_plain_click(0, false, false, false, true));
    }
}
