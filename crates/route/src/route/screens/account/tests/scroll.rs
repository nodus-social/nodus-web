//! A profile asks for its next page the way a timeline does: the sentinel at the foot of the
//! list reaches the viewport and the screen asks for the page after the cursor it holds.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Account;

use super::{profile_account, render_with};
use crate::route::{Runtime, TimelineKind, TimelineReply};

/// A settled profile holding `cursor` as the next page. The scroll trigger is painted with
/// the state the screen handed it, so a test reads the screen's decision out of the HTML.
struct ScrollRuntime {
    cursor: Option<&'static str>,
}

impl Runtime for ScrollRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn now_millis(&self) -> f64 {
        0.0
    }

    fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
        TimelineReply {
            items: Vec::new(),
            cursor: self.cursor.map(ToOwned::to_owned),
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

    fn account(&self, id: &str) -> Option<Account> {
        (id == "42").then(|| profile_account(Vec::new(), 3))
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

/// A cursor left to spend is the one case in which the sentinel may ask for the next page
/// without a press. The button stays below it for a paint with no observer.
#[test]
fn a_profile_with_a_cursor_hands_the_scroll_trigger_an_active_sentinel() {
    let html = render_with(Arc::new(ScrollRuntime {
        cursor: Some("next-cursor"),
    }));

    assert!(html.contains(r#"data-auto-more="asking""#), "{html}");
    assert!(html.contains(">Load more</button>"), "{html}");
}

/// With no cursor the screen has read everything the instance holds, and the sentinel must
/// stay quiet rather than ask again for a page that does not exist.
#[test]
fn a_profile_without_a_cursor_leaves_the_scroll_trigger_idle() {
    let html = render_with(Arc::new(ScrollRuntime { cursor: None }));

    assert!(html.contains(r#"data-auto-more="idle""#), "{html}");
}
