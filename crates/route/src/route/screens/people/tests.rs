//! The followers and following lists page in place the way a timeline does: the sentinel at
//! the foot of the list asks for the next page once the list holds a cursor.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Account;
use nodus_state::page::{PageEntry, PageItems, PageKind};

use super::PeopleList;
use crate::pages::people::Kind;
use crate::route::{Runtime, TimelineKind, TimelineReply};

/// A list holding one account, paged by `cursor`. The scroll trigger is painted with the
/// state the list handed it, so a test reads the list's decision out of the HTML.
struct PagedPeopleRuntime {
    cursor: Option<&'static str>,
}

impl Runtime for PagedPeopleRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn now_millis(&self) -> f64 {
        0.0
    }

    fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
        TimelineReply {
            items: Vec::new(),
            cursor: None,
            held: true,
            unavailable: false,
        }
    }

    fn load_timeline(
        &self,
        _kind: TimelineKind,
        _cursor: Option<String>,
        _done: Callback<Result<(), String>>,
    ) {
    }

    fn page(&self, _kind: &PageKind) -> Option<PageEntry> {
        Some(PageEntry {
            items: PageItems::Accounts(vec![follower()]),
            cursor: self.cursor.map(ToOwned::to_owned),
            fetched_at: None,
        })
    }

    fn infinite_more(&self, active: Signal<bool>, _on_load: Callback<()>) -> Option<ChildrenFn> {
        Some(Arc::new(move || {
            if active.get_untracked() {
                view! { <div data-auto-more="asking"></div> }.into_any()
            } else {
                view! { <div data-auto-more="idle"></div> }.into_any()
            }
        }))
    }
}

fn follower() -> Account {
    Account {
        id: "7".to_owned(),
        acct: "bob@example.org".to_owned(),
        display_name: "Bob".to_owned(),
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
    }
}

fn render_list(runtime: Arc<dyn Runtime>) -> String {
    Owner::new()
        .with(|| view! { <PeopleList runtime=runtime id="42" kind=Kind::Followers/> }.to_html())
}

/// A cursor left to spend renders the fallback Load more button alongside the rich
/// follow rows.
#[test]
fn a_list_with_a_cursor_hands_the_scroll_trigger_an_active_sentinel() {
    let html = render_list(Arc::new(PagedPeopleRuntime {
        cursor: Some("next-cursor"),
    }));

    assert!(html.contains("Load more"), "{html}");
    assert!(html.contains("0 followers"), "{html}");
}

/// With no cursor the list has read everything the instance holds, so no Load more
/// button is rendered.
#[test]
fn a_list_without_a_cursor_leaves_the_scroll_trigger_idle() {
    let html = render_list(Arc::new(PagedPeopleRuntime { cursor: None }));

    assert!(!html.contains("Load more"), "{html}");
}
