//! One status, with the actions a reader can take on it.
//!
//! The card owns the copy it renders: an action returns the status as the instance
//! now reports it, and the card replaces its local copy with that answer. State the SDK
//! owns (which timeline is loaded, where the cursor is) is untouched, because a
//! favourite is not a change to the list — it is a change to one status.

use std::sync::Arc;

use leptos::prelude::*;

use nodus_client_core::model::Status;
use nodus_client_sdk::protocol::Protocol;

use crate::router::{self, Route};
use crate::state::alive::Alive;

mod body;
mod footer;
mod menu;
pub(crate) mod reply;
pub(crate) mod sensitive;
mod share;

use body::StatusBody;
use footer::CardActions;

/// The route to one status, host included.
///
/// A thread link is also a shareable link, so the host travels with the id: a link the app
/// builds itself must not be the one link it cannot read back.
pub(super) fn thread_route(id: &str) -> Route {
    Route::Thread {
        host: crate::state::bridge::session::remembered_host().unwrap_or_default(),
        id: id.to_owned(),
    }
}

/// Whether the thread route has this status open.
///
/// The card for the post the page is already showing must not advertise opening it again.
/// A boost is drawn as the boosted post, so the id compared is the one under the wrapper.
fn is_open_status(route: &Route, id: &str) -> bool {
    matches!(route, Route::Thread { id: thread_id, .. } if thread_id == id)
}

/// The instance a public page's address names, if it names one.
///
/// Both the canonical `/status/{host}/{id}` and `/accounts/{host}/{name}` addresses and
/// the handle forms `/@name@host` and `/@name@host/{id}` parse to a route carrying the
/// host, so the router decides what this page was read from rather than a second prefix
/// check here.
fn host_of_public_path(path: &str) -> Option<String> {
    match Route::from_path(path) {
        Route::Thread { host, .. } => {
            let host = host.trim();
            (!host.is_empty()).then(|| host.to_owned())
        }
        Route::Account(rest) => rest
            .split_once('/')
            .map(|(host, _)| host.trim())
            .filter(|host| !host.is_empty())
            .map(str::to_owned),
        _ => None,
    }
}

/// The instance this public page was read from: the address bar already names it.
fn public_host() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.location().pathname().ok())
            .and_then(|path| host_of_public_path(&path))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// A status card: who wrote it, what it says, and what can be done with it.
///
/// The box, the header, the body and the action row come from `nodus-view`, the component
/// the server paints with. What stays here is what that crate may not know: the router, the
/// transport, and the press target around the body.
#[component]
pub fn StatusCard(status: Status) -> impl IntoView {
    // A boost is shown as the boosted status with a line saying who boosted it: the wrapper
    // carries the booster's account and an empty body, so rendering the wrapper would show
    // a nameless post with no text.
    let booster = status.reblog.as_ref().map(|_| status.account.clone());
    let initial = match status.reblog {
        Some(inner) => *inner,
        None => status,
    };
    // The shared line is frozen at mount: the author, the addresses and the age do not
    // change when a verb answers, so a signal would rebuild the anchors for nothing.
    let header = initial.clone();
    let (shown, set_shown) = signal(initial);
    let (busy, set_busy) = signal(false);
    let (error, set_error) = signal(None::<String>);
    let alive = Alive::new();

    // One copy for the link targets: a signal read inside `href` would rebuild the
    // anchor on every action, and the browser would lose focus on the link.
    let signed_in = crate::state::bridge::with_sdk(|sdk| sdk.state().session.get()).is_some();
    let age = super::format::relative_time(&header.created_at);
    let (author_path, thread_path) = if signed_in {
        // A profile link stays on this origin as a handle path; a remote account carries
        // its own server, and a local one resolves through the session's instance.
        (
            nodus_ui::links::account_path(&header.account.acct),
            thread_route(&header.id).path(),
        )
    } else if let Some(host) = public_host() {
        (
            nodus_ui::links::account_path_for(&header.account.acct, Some(&host)),
            format!("/status/{host}/{}", header.id),
        )
    } else {
        (
            nodus_ui::links::account_path(&header.account.acct),
            thread_route(&header.id).path(),
        )
    };
    let thread_path = StoredValue::new(thread_path);
    // `navigate_href` keeps a handle address (`/@name@server`) in the bar instead of
    // rewriting it to the canonical `/accounts/...` spelling.
    let navigate = Callback::new(move |path: String| router::navigate_href(&path));
    // Which dialect the session speaks decides which verbs the row may draw: a Misskey
    // server answers neither a boost nor a bookmark, so offering one would be offering a
    // button that cannot work.
    let protocol = crate::state::bridge::provider::protocol();
    let misskey = Signal::derive(move || protocol.get() == Protocol::Misskey);
    let tally = crate::state::bridge::misskey::reactions::tally(&header.id);
    let serves = crate::state::bridge::misskey::reactions::serves();
    // The map is asked for on its own, once the probe has said the session speaks Misskey:
    // the first card paints while the probe is still answering, and a status a card received
    // from a public read carries no map to draw.
    let wanted = header.id.clone();
    Effect::new(move |_| {
        if protocol.get() == Protocol::Misskey {
            crate::state::bridge::misskey::reactions::load(&wanted);
        }
    });

    let CardActions {
        on_reply,
        on_boost,
        on_favourite,
        on_bookmark,
        on_react,
        on_unreact,
        before_verbs,
        after_verbs,
    } = footer::card_actions(shown, set_shown, busy, set_busy, set_error, alive);

    // The whole body opens the post: reading it in place is the point of a timeline, and
    // reaching for the timestamp to do it is a second step nobody wants. Links inside the
    // body keep their own destination — the delegated listener already knows a prevented
    // click when it sees one. The post the thread route already has open is the exception:
    // its body is plain content, with no link role, tab stop or press handler to promise an
    // opening that has already happened.
    let open_id = header.id.clone();
    let body: ChildrenFn = Arc::new(move || {
        let path = thread_path.get_value();
        if is_open_status(&router::route().get(), &open_id) {
            view! {
                <div>
                    <StatusBody shown=shown set_shown=set_shown/>
                </div>
            }
            .into_any()
        } else {
            view! {
                <div
                    class="cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-primary"
                    role="link"
                    tabindex="0"
                    on:click={
                        let path = path.clone();
                        move |event: web_sys::MouseEvent| {
                            if event.default_prevented() || inside_control(event.target()) {
                                return;
                            }
                            router::link(event, Route::from_path(&path));
                        }
                    }
                    on:keydown={
                        let path = path.clone();
                        move |event: web_sys::KeyboardEvent| {
                            if event.key() != "Enter" && event.key() != " " {
                                return;
                            }
                            if inside_control(event.target()) {
                                return;
                            }
                            event.prevent_default();
                            router::navigate(Route::from_path(&path));
                        }
                    }
                >
                    <StatusBody shown=shown set_shown=set_shown/>
                </div>
            }
            .into_any()
        }
    });

    // A refused verb arrives after the row is drawn, so its message is the card's, not the
    // row's.
    let extra: ChildrenFn = Arc::new(move || {
        view! {
            <Show when=move || error.get().is_some()>
                <nodus_ui::Note class="text-error text-xs">
                    {move || error.get().unwrap_or_default()}
                </nodus_ui::Note>
            </Show>
        }
        .into_any()
    });

    // The shared card unwraps a boost itself, so a boosted row hands it a wrapper that names
    // the booster and carries the status this card's signal holds: rebuilding that wrapper
    // from `shown` is what keeps the line and the counts in step after a verb answers.
    let painted = move || match &booster {
        None => shown.get(),
        Some(account) => {
            let inner = shown.get();
            let mut outer = inner.clone();
            outer.account = account.clone();
            outer.reblog = Some(Box::new(inner));
            outer
        }
    };

    view! {
        {move || view! {
            <nodus_ui::status_card::StatusCard
                status=painted()
                age=age.clone()
                author_path=author_path.clone()
                thread_path=thread_path.get_value()
                on_navigate=navigate
                on_reply=Some(on_reply)
                on_boost=(!misskey.get()).then_some(on_boost)
                on_favourite=Some(on_favourite)
                on_bookmark=(!misskey.get()).then_some(on_bookmark)
                before_verbs=before_verbs.clone()
                after_verbs=after_verbs.clone()
                reactions=if misskey.get() { tally.get() } else { None }
                on_react=(misskey.get() && serves.get()).then_some(on_react)
                on_unreact=(misskey.get() && serves.get()).then_some(on_unreact)
                reactions_note=(misskey.get() && !serves.get())
                    .then(|| "This instance does not serve reactions.".to_owned())
                body=body.clone()
                extra=extra.clone()
            />
        }}
    }
}

/// Whether the press landed on something that owns its own click.
///
/// The body wrapper opens the post on any press, which is what a reader expects from the
/// text — but a picture, a poll option, a link or the "show content" summary all have a
/// destination of their own, and stealing it made the card feel broken.
fn inside_control(target: Option<web_sys::EventTarget>) -> bool {
    use wasm_bindgen::JsCast as _;

    target
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| {
            element
                .closest("a, button, input, textarea, select, summary, video, audio")
                .ok()
                .flatten()
        })
        .is_some()
}

#[cfg(test)]
mod tests {
    use super::{host_of_public_path, is_open_status};
    use crate::router::Route;

    #[test]
    fn only_the_thread_route_for_this_post_is_open() {
        let open = Route::Thread {
            host: "stub.instance".to_owned(),
            id: "100".to_owned(),
        };
        assert!(is_open_status(&open, "100"));
        assert!(!is_open_status(&open, "101"));
        assert!(is_open_status(
            &Route::Thread {
                host: String::new(),
                id: "100".to_owned(),
            },
            "100"
        ));
        assert!(!is_open_status(&Route::Home, "100"));
        assert!(!is_open_status(&Route::Account("ada".to_owned()), "100"));
    }

    #[test]
    fn a_public_page_names_its_host_in_every_address_form() {
        for path in [
            "/@ada@stub.instance",
            "/@ada@stub.instance/100",
            "/accounts/stub.instance/ada",
            "/status/stub.instance/100",
        ] {
            assert_eq!(
                host_of_public_path(path),
                Some("stub.instance".to_owned()),
                "{path}"
            );
        }
    }

    #[test]
    fn a_bare_or_hostless_public_path_names_no_instance() {
        for path in ["/@ada", "/accounts/123", "/status/100", "/home"] {
            assert_eq!(host_of_public_path(path), None, "{path}");
        }
    }
}
