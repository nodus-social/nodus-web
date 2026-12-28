//! The reply box under a thread: the normal composer, with the parent already chosen.

use leptos::prelude::*;
use nodus_client_core::model::{Status, Visibility};

use crate::router::{self, REPLY_HASH};
use crate::routes::compose::inline::{InlineComposer, focus_composer};

/// Frames to keep the reply composer waiting for its async editor, about two seconds at
/// 60fps and matching the editor bundle's own mount window.
#[cfg(target_arch = "wasm32")]
const FOCUS_WAIT_FRAMES: u32 = 120;

/// Whether focus still belongs to the reply composer target.
#[cfg(target_arch = "wasm32")]
fn reply_has_focus(selector: &str) -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
        .is_some_and(|active| active.closest(selector).ok().flatten().is_some())
}

/// Writes a reply, and hands the posts back to the thread that is already on screen.
#[component]
pub(crate) fn ReplyComposer(parent: String, replies: RwSignal<Vec<Status>>) -> impl IntoView {
    let initial_visibility = crate::state::bridge::with_sdk(|sdk| {
        sdk.read_status(&parent)
            .map(|status| status.visibility)
            .unwrap_or(Visibility::Public)
    });
    let on_posted = Callback::new(move |posted: Vec<Status>| {
        replies.update(|replies| replies.extend(posted));
    });
    let host = NodeRef::<leptos::html::Div>::new();

    // A Reply click leaves the thread route unchanged when the reader is already in it,
    // so the route signal cannot be the trigger: every click bumps the router's intent
    // counter instead, and this effect answers both that and the first mount of a
    // `#reply` address. The wrapper node is the scroll target; the editor inside owns
    // the field that takes focus.
    #[cfg(target_arch = "wasm32")]
    {
        let intent = router::reply_focus_intent();
        Effect::new(move |_| {
            let _ = intent.get();
            if !router::location_hash_is(REPLY_HASH) {
                return;
            }
            let Some(element) = host.get() else {
                return;
            };
            element.scroll_into_view();
            focus_composer();
            // ProseMirror mounts from its own effect once the async bundle lands. Keep the
            // wrapper focused while that runs, then let the mounted editor take the caret;
            // stop as soon as the reader moves focus somewhere else or leaves the fragment.
            let selector = format!("#{REPLY_HASH}");
            leptos::task::spawn_local(async move {
                for _ in 0..FOCUS_WAIT_FRAMES {
                    nodus_ui::script::next_frame().await;
                    if !router::location_hash_is(REPLY_HASH) || !reply_has_focus(&selector) {
                        return;
                    }
                    element.scroll_into_view();
                    if nodus_editor::focus_active() {
                        return;
                    }
                    focus_composer();
                }
            });
        });
    }

    view! {
        <div id=REPLY_HASH node_ref=host>
            <InlineComposer
                reply_to=Some(parent)
                on_posted=Some(on_posted)
                heading="Reply"
                initial_visibility=Some(initial_visibility)
            />
        </div>
    }
}
