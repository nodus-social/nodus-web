//! What the author of a status can do to it.
//!
//! Only rendered for the signed-in account's own statuses: the instance answers 403 for
//! anyone else, and showing a button that always fails is worse than showing none.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::{ProfilePostQuery, Status, Visibility};
use nodus_client_sdk::Command;
use nodus_client_sdk::page::{PageItems, PageKind};
use nodus_client_sdk::protocol::Protocol;

use crate::router::{self, Route};
use crate::state::alive::Alive;
use crate::state::bridge::{actions, provider, with_sdk};

/// Edit and delete, for the author.
#[component]
pub fn StatusMenu(
    shown: ReadSignal<Status>,
    set_shown: WriteSignal<Status>,
    set_error: WriteSignal<Option<String>>,
) -> impl IntoView {
    let alive = Alive::new();
    let mine = move || {
        let status = shown.get();
        actions::viewer_id().is_some_and(|id| id == status.account.id)
    };
    let protocol = provider::protocol();

    let toggle_pin = move |on: bool| {
        let status = shown.get_untracked();
        spawn_local(async move {
            match actions::pin(&status.id, on).await {
                Ok(updated) => {
                    with_sdk(|sdk| {
                        sdk.dispatch(Command::StatusesUpserted {
                            statuses: vec![updated.clone()],
                        });
                        let key = PageKind::AccountStatuses(
                            updated.account.id.clone(),
                            ProfilePostQuery::pinned(),
                        );
                        if let Some(entry) = sdk.page(&key) {
                            let mut items = match entry.items {
                                PageItems::Statuses(list) => list,
                                _ => Vec::new(),
                            };
                            items.retain(|known| known.id != updated.id);
                            if on {
                                items.insert(0, updated.clone());
                            }
                            sdk.adopt_items(key, PageItems::Statuses(items), entry.cursor);
                        }
                    });
                    let _ = set_shown.try_update(|held: &mut Status| {
                        if held.id == updated.id {
                            *held = updated.clone();
                        }
                    });
                }
                Err(message) => alive.if_alive(|| set_error.set(Some(message))),
            }
        });
    };

    let remove = move || {
        let status = shown.get_untracked();
        if !web_sys::window()
            .and_then(|window| window.confirm_with_message("Delete this status?").ok())
            .unwrap_or(false)
        {
            return;
        }
        spawn_local(async move {
            match actions::delete_status(&status.id).await {
                // The status has no page left to show, and every list holding it is stale.
                Ok(()) => router::navigate(Route::Home),
                Err(message) => alive.if_alive(|| set_error.set(Some(message))),
            }
        });
    };

    view! {
        <Show when=mine>
            {move || {
                let status = shown.get();
                let id = status.id;
                let pinned = status.pinned.unwrap_or(false);
                let eligible = protocol.get() != Protocol::Misskey
                    && (pinned
                        || (matches!(status.visibility, Visibility::Public | Visibility::Unlisted)
                            && status.in_reply_to_id.is_none()));
                let for_edit = id.clone();
                if eligible {
                    view! {
                        <nodus_ui::status_menu::StatusMenu
                            id=id
                            pinned=pinned
                            on_edit=Callback::new(move |()| {
                                router::navigate(Route::ComposeEdit(for_edit.clone()));
                            })
                            on_delete=Callback::new(move |()| remove())
                            on_pin=Callback::new(move |on: bool| toggle_pin(on))
                        />
                    }
                    .into_any()
                } else {
                    view! {
                        <nodus_ui::status_menu::StatusMenu
                            id=id
                            pinned=pinned
                            on_edit=Callback::new(move |()| {
                                router::navigate(Route::ComposeEdit(for_edit.clone()));
                            })
                            on_delete=Callback::new(move |()| remove())
                        />
                    }
                    .into_any()
                }
            }}
        </Show>
    }
}
