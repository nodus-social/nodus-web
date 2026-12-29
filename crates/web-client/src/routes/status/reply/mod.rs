//! The reply box under a thread: the normal composer, with the parent already chosen.

use std::collections::HashSet;

use leptos::prelude::*;
use nodus_client_core::model::{Status, Visibility};

use crate::router::{self, REPLY_HASH};
use crate::routes::compose::inline::{InlineComposer, focus_composer};
use crate::state::bridge::actions;

/// Frames to keep the reply composer waiting for its async editor, about two seconds at
/// 60fps and matching the editor bundle's own mount window.
#[cfg(target_arch = "wasm32")]
const FOCUS_WAIT_FRAMES: u32 = 120;

/// Builds the leading `@acct ` mention prefix for replies to a direct message so every
/// participant remains addressed. Returns `None` for non-direct parents or when no other
/// participant handle is present.
pub(crate) fn direct_reply_prefix(parent: &Status, viewer_id: Option<&str>) -> Option<String> {
    if parent.visibility != Visibility::Direct {
        return None;
    }
    let mut seen = HashSet::new();
    let mut handles = Vec::new();
    let mut push = |id: &str, acct: &str| {
        if viewer_id == Some(id) {
            return;
        }
        let handle = acct.trim().trim_start_matches('@');
        if handle.is_empty() {
            return;
        }
        let key = handle.to_ascii_lowercase();
        if seen.insert(key) {
            handles.push(format!("@{handle}"));
        }
    };
    push(&parent.account.id, &parent.account.acct);
    for mention in &parent.mentions {
        push(&mention.id, &mention.acct);
    }
    if handles.is_empty() {
        return None;
    }
    let mut prefix = handles.join(" ");
    prefix.push(' ');
    Some(prefix)
}

fn find_parent_status(id: &str) -> Option<Status> {
    crate::state::bridge::with_sdk(|sdk| sdk.read_status(id))
        .or_else(|| crate::state::bridge::seed::painted_status(id))
        .or_else(|| crate::state::runtime::find_public_status(id))
}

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
    let parent_status = find_parent_status(&parent);
    let viewer_id = actions::viewer_id();
    let initial_visibility = parent_status.as_ref().map(|status| status.visibility);
    let initial_text = parent_status
        .as_ref()
        .and_then(|status| direct_reply_prefix(status, viewer_id.as_deref()));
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
                initial_visibility=initial_visibility
                initial_text=initial_text
            />
        </div>
    }
}

#[cfg(test)]
mod tests {
    use nodus_client_core::model::{Account, Mention, Status, Visibility};

    use super::direct_reply_prefix;

    fn sample_status(visibility: Visibility) -> Status {
        Status {
            id: "1".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            content: "<p>hi</p>".to_owned(),
            visibility,
            account: Account {
                id: "alice-id".to_owned(),
                acct: "alice@example.org".to_owned(),
                display_name: "Alice".to_owned(),
                note: String::new(),
                avatar: String::new(),
                avatar_meta: None,
                created_at: None,
                language: None,
                location: None,
                birthday: None,
                avatar_blurhash: None,
                banner_blurhash: None,
                header: String::new(),
                header_meta: None,
                bot: false,
                locked: false,
                followers_count: 0,
                following_count: 0,
                statuses_count: 0,
                last_status_at: None,
                discoverable: None,
                indexable: None,
                noindex: None,
                fields: Vec::new(),
                also_known_as: Vec::new(),
                moved_to: None,
                emojis: Vec::new(),
                roles: Vec::new(),
                avatar_decorations: Vec::new(),
                is_cat: false,
                online_status: None,
                followers_visibility: None,
                following_visibility: None,
            },
            favourites_count: 0,
            reblogs_count: 0,
            replies_count: 0,
            favourited: false,
            reblogged: false,
            bookmarked: false,
            reblog: None,
            quote: None,
            in_reply_to_id: None,
            group_id: None,
            emojis: Vec::new(),
            url: None,
            sensitive: false,
            spoiler_text: String::new(),
            language: None,
            content_format: None,
            content_source: None,
            media_attachments: Vec::new(),
            mentions: vec![
                Mention {
                    id: "viewer-id".to_owned(),
                    username: "me".to_owned(),
                    acct: "me@local.test".to_owned(),
                    url: String::new(),
                },
                Mention {
                    id: "bob-id".to_owned(),
                    username: "bob".to_owned(),
                    acct: "@bob@other.test".to_owned(),
                    url: String::new(),
                },
                Mention {
                    id: "alice-id".to_owned(),
                    username: "alice".to_owned(),
                    acct: "ALICE@example.org".to_owned(),
                    url: String::new(),
                },
            ],
            tags: Vec::new(),
            poll: None,
            edited_at: None,
            pinned: None,
            card: None,
            reactions: Vec::new(),
            viewer_reaction: None,
            place: None,
            event: None,
        }
    }

    #[test]
    fn direct_reply_prefix_includes_other_participants_deduplicated() {
        let dm = sample_status(Visibility::Direct);
        assert_eq!(
            direct_reply_prefix(&dm, Some("viewer-id")).as_deref(),
            Some("@alice@example.org @bob@other.test ")
        );

        let public = sample_status(Visibility::Public);
        assert_eq!(direct_reply_prefix(&public, Some("viewer-id")), None);

        let mut self_only = sample_status(Visibility::Direct);
        self_only.mentions.clear();
        assert_eq!(direct_reply_prefix(&self_only, Some("alice-id")), None);
    }
}
