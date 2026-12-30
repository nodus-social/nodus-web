//! Settings card for adding or removing pinned remote Misskey live timelines.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::state::alive::Alive;
use crate::state::bridge::{remote_timeline, style};

/// Lets Nodus users pin any remote Misskey server's live timeline into their sidebar.
#[component]
pub fn RemoteTimelinesCard() -> impl IntoView {
    let alive = Alive::new();
    let is_nodus = Memo::new(move |_| {
        matches!(
            crate::state::bridge::provider::protocol().get(),
            nodus_client_sdk::Protocol::Nodus
        )
    });
    let host_input = RwSignal::new(String::new());
    let channel_input = RwSignal::new(String::from("local"));
    let label_input = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let message = RwSignal::new(None::<String>);

    let pinned_feeds = Memo::new(move |_| {
        style::active_style_signal()
            .get()
            .nav
            .items
            .into_iter()
            .filter(|item| item.path.starts_with("/remote/"))
            .collect::<Vec<_>>()
    });

    let add_feed = move |_| {
        if busy.get_untracked() {
            return;
        }
        let host = host_input.get_untracked();
        let ch = channel_input.get_untracked();
        let label = label_input.get_untracked();
        busy.set(true);
        message.set(None);
        spawn_local(async move {
            let opt_label = (!label.trim().is_empty()).then_some(label.as_str());
            let res = remote_timeline::pin_remote_timeline(&host, &ch, opt_label).await;
            alive.if_alive(|| {
                busy.set(false);
                match res {
                    Ok(()) => {
                        host_input.set(String::new());
                        label_input.set(String::new());
                        message.set(Some(String::from("Added to sidebar.")));
                    }
                    Err(err) => message.set(Some(err)),
                }
            });
        });
    };

    view! {
        <Show when=move || is_nodus.get()>
            <nodus_ui::components::panel::Panel title="Remote Misskey live timelines">
                <div class="flex flex-col gap-3">
                    <p class="text-sm opacity-70">
                        "Pin any Misskey server’s live feed to your sidebar. Opening it activates one shared server WebSocket and DB sync while at least one viewer is connected; it stops automatically when everyone leaves."
                    </p>

                    <div class="flex flex-wrap items-center gap-2">
                        <input
                            type="text"
                            class="input input-bordered input-sm flex-1 min-w-44"
                            aria-label="Remote Misskey server host"
                            placeholder="misskey.io"
                            prop:value=move || host_input.get()
                            on:input=move |ev| host_input.set(event_target_value(&ev))
                        />
                        <select
                            class="select select-bordered select-sm"
                            aria-label="Remote timeline channel"
                            prop:value=move || channel_input.get()
                            on:change=move |ev| channel_input.set(event_target_value(&ev))
                        >
                            <option value="local">"Local"</option>
                            <option value="hybrid">"Hybrid"</option>
                            <option value="global">"Global"</option>
                        </select>
                        <input
                            type="text"
                            class="input input-bordered input-sm w-40"
                            aria-label="Optional sidebar label"
                            placeholder="Label (optional)"
                            prop:value=move || label_input.get()
                            on:input=move |ev| label_input.set(event_target_value(&ev))
                        />
                        <button
                            type="button"
                            class="btn btn-primary btn-sm"
                            disabled=move || busy.get()
                            on:click=add_feed
                        >
                            "Add to sidebar"
                        </button>
                    </div>

                    {move || message.get().map(|m| view! { <span class="text-xs opacity-75">{m}</span> })}

                    <ul class="flex flex-col gap-2">
                        {move || {
                            pinned_feeds
                                .get()
                                .into_iter()
                                .map(|item| {
                                    let open_href = item.path.clone();
                                    let remove_path = item.path.clone();
                                    view! {
                                        <li class="flex items-center gap-2 rounded-box border border-base-300 px-3 py-2 text-sm">
                                            <span class="min-w-0 flex-1 truncate font-medium">{item.label}</span>
                                            <span class="truncate text-xs opacity-60">{item.path}</span>
                                            <a class="btn btn-ghost btn-xs" href=open_href>"Open"</a>
                                            <button
                                                type="button"
                                                class="btn btn-ghost btn-xs"
                                                disabled=move || busy.get()
                                                on:click=move |_| {
                                                    let target = remove_path.clone();
                                                    busy.set(true);
                                                    spawn_local(async move {
                                                        let res = remote_timeline::unpin_remote_timeline(&target).await;
                                                        alive.if_alive(|| {
                                                            busy.set(false);
                                                            if let Err(err) = res {
                                                                message.set(Some(err));
                                                            }
                                                        });
                                                    });
                                                }
                                            >
                                                "Remove"
                                            </button>
                                        </li>
                                    }
                                })
                                .collect_view()
                        }}
                    </ul>
                </div>
            </nodus_ui::components::panel::Panel>
        </Show>
    }
}
