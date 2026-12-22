//! Relays: the servers this instance forwards its public posts to.
//!
//! The instance answers three requests — list, subscribe, remove — and the screen's state
//! is what those answers say, not what the press hoped. A new row is drawn from the DTO the
//! instance returns, still `pending`, and a refusal is drawn with the server's own sentence:
//! it is written to be shown, and it names the remedy.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_pages::pages::admin::relays::{RelayRow, RelaysPage};

use crate::state::alive::Alive;
use crate::state::bridge::{admin, revision};

/// The relays section: read the list, add an inbox, confirm a removal.
#[component]
pub fn Relays() -> impl IntoView {
    let revision = revision();
    let (items, set_items) = signal(Vec::<RelayRow>::new());
    let (inbox, set_inbox) = signal(String::new());
    let (loading, set_loading) = signal(true);
    let (busy, set_busy) = signal(false);
    let (read_error, set_read_error) = signal(None::<String>);
    let (write_error, set_write_error) = signal(None::<String>);
    let (confirming, set_confirming) = signal(None::<RelayRow>);
    // The read has one trigger of its own: Retry after a failure. The shared revision is
    // the other, because a grant or session change can change the answer.
    let (attempt, set_attempt) = signal(0_u32);
    let alive = Alive::new();

    Effect::new(move |_| {
        revision.get();
        attempt.get();
        set_loading.set(true);
        spawn_local(async move {
            let answer = admin::relays().await;
            alive.if_alive(|| match answer {
                Ok(list) => {
                    set_items.set(list.into_iter().map(row).collect());
                    set_read_error.set(None);
                }
                Err(message) => set_read_error.set(Some(sentence(message))),
            });
            alive.if_alive(|| set_loading.set(false));
        });
    });

    let retry = Callback::new(move |()| set_attempt.update(|count| *count += 1));

    let enter = Callback::new(move |value: String| set_inbox.set(value));

    let add = Callback::new(move |()| {
        let typed = inbox.get_untracked().trim().to_owned();
        if typed.is_empty() {
            return;
        }
        set_busy.set(true);
        set_write_error.set(None);
        spawn_local(async move {
            match admin::subscribe_relay(&typed).await {
                Ok(relay) => alive.if_alive(|| {
                    set_items.update(|rows| rows.push(row(relay)));
                    set_inbox.set(String::new());
                }),
                Err(message) => alive.if_alive(|| set_write_error.set(Some(sentence(message)))),
            }
            alive.if_alive(|| set_busy.set(false));
        });
    });

    let ask_remove = Callback::new(move |relay: RelayRow| set_confirming.set(Some(relay)));
    let cancel_remove = Callback::new(move |()| set_confirming.set(None));
    let remove = Callback::new(move |id: String| {
        set_busy.set(true);
        set_write_error.set(None);
        spawn_local(async move {
            match admin::unsubscribe_relay(&id).await {
                Ok(()) => {
                    alive.if_alive(|| set_items.update(|rows| rows.retain(|row| row.id != id)))
                }
                // The row stays: the instance refused the removal, so the relay is still
                // subscribed, and a list that dropped it would be the screen lying.
                Err(message) => alive.if_alive(|| set_write_error.set(Some(sentence(message)))),
            }
            alive.if_alive(|| {
                set_confirming.set(None);
                set_busy.set(false);
            });
        });
    });

    view! {
        <RelaysPage
            items=items
            inbox=inbox
            loading=loading
            busy=busy
            read_error=read_error
            write_error=write_error
            confirming=confirming
            on_inbox=Some(enter)
            on_add=Some(add)
            on_retry=Some(retry)
            on_ask_remove=Some(ask_remove)
            on_cancel_remove=Some(cancel_remove)
            on_remove=Some(remove)
            write=Some(admin::may_write())
        />
    }
}

/// The row the page draws, from the row the instance answered.
fn row(relay: admin::Relay) -> RelayRow {
    RelayRow {
        id: relay.id,
        inbox_url: relay.inbox_url,
        state: relay.state,
    }
}

/// The instance's sentence, without the status the transport puts in front of it.
///
/// The backend words a refused relay for a moderator to read, so "instance returned 422:"
/// is the transport's bookkeeping, not part of the answer.
fn sentence(problem: String) -> String {
    match problem.split_once(": ") {
        Some((lead, rest)) if lead.starts_with("instance returned ") => rest.to_owned(),
        _ => problem,
    }
}
