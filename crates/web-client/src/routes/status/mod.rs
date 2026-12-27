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
mod reaction_picker;
pub(crate) mod reply;
pub(crate) mod sensitive;
mod share;

use body::StatusBody;
use footer::CardActions;
use reaction_picker::{ReactionPicker, catalogue_for};

/// Whether the thread route has this status open.
///
/// The card for the post the page is already showing must not advertise opening it again.
/// A boost is drawn as the boosted post, so the id compared is the one under the wrapper.
fn is_open_status(route: &Route, id: &str) -> bool {
    matches!(route, Route::Thread { id: thread_id, .. } if thread_id == id)
}

/// A status card: who wrote it, what it says, and what can be done with it.
///
/// The box, the header, the body and the action row come from `nodus-view`, the component
/// the server paints with. What stays here is what that crate may not know: the router, the
/// transport, and the press target around the body.
#[component]
pub fn StatusCard(
    status: Status,
    /// Whether the card is compact on a timeline or open on its thread page.
    #[prop(default = nodus_ui::media_grid::GalleryMode::Compact)]
    gallery: nodus_ui::media_grid::GalleryMode,
) -> impl IntoView {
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
    // anchor on every action, and the browser would lose focus on the link. The shared
    // link hosts are in scope from the route root, so host and session rules agree with
    // the server paint and with every other card.
    let age = super::format::relative_time(&header.created_at);
    let author_path = nodus_ui::links::account_path(&header.account.acct);
    let thread_path =
        nodus_ui::links::status_path(&header.account.acct, &header.id, header.url.as_deref());
    let thread_path = StoredValue::new(thread_path);
    // `navigate_href` keeps a handle address (`/@name@server`, `/@name@server/{id}`) in the
    // bar instead of rewriting it to the canonical `/accounts/...` or `/status/...` spelling.
    let navigate = Callback::new(move |path: String| router::navigate_href(&path));
    // Which dialect the session speaks decides which verbs the row may draw: a Misskey
    // server answers neither a boost nor a bookmark, so offering one would be offering a
    // button that cannot work.
    let protocol = crate::state::bridge::provider::protocol();
    let misskey = Signal::derive(move || protocol.get() == Protocol::Misskey);
    let nodus = Signal::derive(move || protocol.get() == Protocol::Nodus);
    let tally = crate::state::bridge::misskey::reactions::tally(&header.id);
    let serves = crate::state::bridge::misskey::reactions::serves();
    // Every verb in the row needs a session: a shared link read by a visitor has no token,
    // so the row keeps its boxes and counts without drawing buttons that could only fail.
    // The revision is read so a session that lands after the first paint still adds them.
    let signed_in = Signal::derive(move || {
        crate::state::bridge::revision().get();
        crate::state::bridge::session_identity().is_some()
    });
    // The map is asked for on its own, once the probe has said the session speaks Misskey:
    // the first card paints while the probe is still answering, and a status a card received
    // from a public read carries no map to draw. Gated on `mounted` so the first hydration
    // pass matches the server's SSR paint (which renders no interactive reaction picker)
    // before effects mount the live reaction row.
    let (mounted, set_mounted) = signal(false);
    Effect::new(move |_| set_mounted.set(true));
    let reaction_tally = Signal::derive(move || {
        if !mounted.get() {
            return None;
        }
        let status = shown.get();
        let entries: Vec<(String, u64)> = status
            .reactions
            .iter()
            .map(|reaction| (reaction.reaction.clone(), reaction.count))
            .collect();
        let interactive = nodus.get() && signed_in.get();
        if !interactive && entries.is_empty() {
            return None;
        }
        let mine = status.viewer_reaction.clone();
        let reacted = mine.is_some();
        Some(nodus_ui::status_footer::ReactionTally {
            entries,
            mine,
            reacted,
        })
    });
    let interactive_reactions = Signal::derive(move || {
        mounted.get() && ((misskey.get() && serves.get()) || (nodus.get() && signed_in.get()))
    });
    let instance_emojis = crate::routes::compose::inline::emoji::catalogue();
    let fallback_host = nodus_ui::links::hosts()
        .source_host()
        .map(str::to_owned)
        .unwrap_or_default();
    let picker_catalogue = Signal::derive(move || {
        let status = shown.get();
        let host = crate::state::bridge::session_host().unwrap_or_else(|| fallback_host.clone());
        catalogue_for(&status, &instance_emojis.get(), &host)
    });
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
    let picker_slot: ChildrenFn = Arc::new(move || {
        view! { <ReactionPicker catalogue=picker_catalogue on_pick=on_react/> }.into_any()
    });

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
                    <StatusBody shown=shown set_shown=set_shown gallery=gallery/>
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
                            router::link(event, &path);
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
                            router::navigate_href(&path);
                        }
                    }
                >
                    <StatusBody shown=shown set_shown=set_shown gallery=gallery/>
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
                on_boost=(mounted.get() && !misskey.get() && signed_in.get()).then_some(on_boost)
                on_favourite=(mounted.get() && signed_in.get()).then_some(on_favourite)
                on_bookmark=(mounted.get() && !misskey.get() && signed_in.get()).then_some(on_bookmark)
                before_verbs=before_verbs.clone()
                after_verbs=after_verbs.clone()
                reactions=if !mounted.get() {
                    None
                } else if misskey.get() {
                    tally.get()
                } else {
                    reaction_tally.get()
                }
                on_react=interactive_reactions.get().then_some(on_react)
                on_unreact=interactive_reactions.get().then_some(on_unreact)
                picker=interactive_reactions.get().then(|| picker_slot.clone())
                reactions_note=(misskey.get() && !serves.get())
                    .then(|| "This instance does not serve reactions.".to_owned())
                body=body.clone()
                extra=extra.clone()
                gallery=gallery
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
    use super::is_open_status;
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
}
