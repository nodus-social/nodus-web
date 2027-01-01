//! Live remote Misskey timeline screen backed by one shared server WebSocket + DB sync.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::Status;
use nodus_ui::components::page_header::PageHeader;

use crate::state::alive::Alive;
use crate::state::bridge::{remote_timeline, style};

const MAX_TIMELINE_ITEMS: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq)]
enum LiveStatus {
    Connecting,
    Live,
    Paused,
    Error,
}

/// Screen displaying a remote Misskey instance's `local`, `hybrid`, or `global` live feed.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "owns remote timeline seed paging, EventSource lifecycle, buffering, and pin control"
)]
pub fn RemoteTimelineScreen(host: String, channel: String) -> impl IntoView {
    let alive = Alive::new();
    let host_key = host.trim().to_ascii_lowercase();
    let ch_key = remote_timeline::normalize_channel(&channel).to_owned();
    let current_path = remote_timeline::route_path(&host_key, &ch_key);

    let items = RwSignal::new(Vec::<Status>::new());
    let anchored_items = Memo::new(move |previous: Option<&Vec<Status>>| {
        let next = items.get();
        nodus_ui::scroll_anchor::preserve_on_change(previous, &next);
        next
    });
    let pending_new = RwSignal::new(Vec::<Status>::new());
    let next_until_id = RwSignal::new(None::<String>);
    let loading = RwSignal::new(true);
    let loading_more = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let live_status = RwSignal::new(LiveStatus::Connecting);
    let subscribers = RwSignal::new(0usize);
    let paused = RwSignal::new(false);
    let pin_busy = RwSignal::new(false);

    let is_nodus = Memo::new(move |_| {
        matches!(
            crate::state::bridge::provider::protocol().get(),
            nodus_client_sdk::Protocol::Nodus
        )
    });
    let path_for_pin = StoredValue::new(current_path.clone());
    let is_pinned = Memo::new(move |_| {
        let target = path_for_pin.get_value();
        style::active_style_signal()
            .get()
            .nav
            .items
            .iter()
            .any(|item| item.path == target)
    });

    // Initial seed page load.
    {
        let host = host_key.clone();
        let ch = ch_key.clone();
        Effect::new(move |_| {
            let host = host.clone();
            let ch = ch.clone();
            loading.set(true);
            error.set(None);
            spawn_local(async move {
                let res = remote_timeline::fetch_page(&host, &ch, None).await;
                alive.if_alive(|| {
                    loading.set(false);
                    match res {
                        Ok(page) => {
                            items.set(page.items);
                            next_until_id.set(page.next_until_id);
                            subscribers.set(page.subscribers);
                        }
                        Err(err) => {
                            error.set(Some(err));
                            live_status.set(LiveStatus::Error);
                        }
                    }
                });
            });
        });
    }

    // Live stream lifecycle: prefers the single multiplexed Nodus Client Sync WS
    // (`remote_timeline:<host>:<channel>`), dropping the ref-counted subscription on
    // pause/navigation. Falls back gracefully to the existing SSE EventSource only if
    // the WebSocket enters Fallback state (failed to open / unsupported).
    #[cfg(target_arch = "wasm32")]
    {
        use crate::state::bridge::client_sync::{self, ClientSyncEvent, ClientSyncState};

        let host_ws = host_key.clone();
        let ch_ws = ch_key.clone();
        let apply_status = Callback::new(move |status: Status| {
            alive.if_alive(|| {
                live_status.set(LiveStatus::Live);
                let scroll_y = web_sys::window()
                    .and_then(|w| w.scroll_y().ok())
                    .unwrap_or(0.0);
                if scroll_y > 150.0 {
                    pending_new.update(|buf| {
                        if !buf.iter().any(|s| s.id == status.id)
                            && !items.with_untracked(|cur| cur.iter().any(|s| s.id == status.id))
                        {
                            buf.insert(0, status);
                        }
                    });
                } else {
                    items.update(|list| {
                        if let Some(existing) = list.iter_mut().find(|s| s.id == status.id) {
                            *existing = status;
                        } else {
                            list.insert(0, status);
                            list.truncate(MAX_TIMELINE_ITEMS);
                        }
                    });
                }
            });
        });
        let apply_delete = Callback::new(move |deleted_id: String| {
            let deleted_id = deleted_id.trim().to_owned();
            if deleted_id.is_empty() {
                return;
            }
            alive.if_alive(|| {
                items.update(|list| list.retain(|s| s.id != deleted_id));
                pending_new.update(|buf| buf.retain(|s| s.id != deleted_id));
            });
        });

        let refresh_host = host_key.clone();
        let refresh_ch = ch_key.clone();
        Effect::new(move |_| {
            if !is_nodus.get() || paused.get() {
                live_status.set(LiveStatus::Paused);
                return;
            }
            let topic = format!("remote_timeline:{host_ws}:{ch_ws}");
            let r_host = refresh_host.clone();
            let r_ch = refresh_ch.clone();
            live_status.set(match client_sync::state().get_untracked() {
                ClientSyncState::Open => LiveStatus::Live,
                _ => LiveStatus::Connecting,
            });
            let guard = client_sync::subscribe(
                topic,
                Callback::new(move |event: ClientSyncEvent| match event {
                    ClientSyncEvent::Event { kind, payload, .. } => match kind.as_str() {
                        "remote.status" | "status.upsert" => {
                            let raw = payload.get("status").unwrap_or(&payload);
                            if let Ok(status) = serde_json::from_value::<Status>(raw.clone()) {
                                apply_status.run(status);
                            }
                        }
                        "remote.delete" | "status.delete" => {
                            if let Some(id) = payload
                                .as_str()
                                .or_else(|| payload.get("id").and_then(serde_json::Value::as_str))
                            {
                                apply_delete.run(id.to_owned());
                            }
                        }
                        "remote.stream_status" | "status" => {
                            if let Ok(info) = serde_json::from_value::<
                                remote_timeline::RemoteStreamStatus,
                            >(payload)
                            {
                                alive.if_alive(|| {
                                    subscribers.set(info.subscribers);
                                    if info.active {
                                        live_status.set(LiveStatus::Live);
                                    }
                                });
                            }
                        }
                        _ => {}
                    },
                    ClientSyncEvent::Resync { .. } => {
                        let host = r_host.clone();
                        let ch = r_ch.clone();
                        spawn_local(async move {
                            if let Ok(page) = remote_timeline::fetch_page(&host, &ch, None).await {
                                alive.if_alive(|| {
                                    subscribers.set(page.subscribers);
                                    items.update(|list| {
                                        for s in page.items.into_iter().rev() {
                                            if !list.iter().any(|cur| cur.id == s.id) {
                                                list.insert(0, s);
                                            }
                                        }
                                        list.truncate(MAX_TIMELINE_ITEMS);
                                    });
                                });
                            }
                        });
                    }
                }),
            );
            let guard = StoredValue::new_local(guard);
            on_cleanup(move || {
                guard.update_value(client_sync::UnsubscribeGuard::unsubscribe);
                guard.dispose();
            });
        });

        // Graceful SSE fallback when the multiplexed WebSocket fails to open.
        let host_sse = host_key.clone();
        let ch_sse = ch_key.clone();
        Effect::new(move |_| {
            use wasm_bindgen::JsCast as _;
            use wasm_bindgen::closure::Closure;

            if !is_nodus.get() || paused.get() {
                return;
            }
            match client_sync::state().get() {
                ClientSyncState::Open => {
                    live_status.set(LiveStatus::Live);
                    return;
                }
                ClientSyncState::Fallback => {}
                ClientSyncState::Idle | ClientSyncState::Connecting => {
                    return;
                }
            }

            let Ok(url) = remote_timeline::stream_url(&host_sse, &ch_sse) else {
                live_status.set(LiveStatus::Error);
                return;
            };
            live_status.set(LiveStatus::Connecting);
            let Ok(es) = web_sys::EventSource::new(&url) else {
                live_status.set(LiveStatus::Error);
                return;
            };

            let on_status = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
                move |ev: web_sys::MessageEvent| {
                    let Some(text) = ev.data().as_string() else {
                        return;
                    };
                    if let Ok(info) =
                        serde_json::from_str::<remote_timeline::RemoteStreamStatus>(&text)
                    {
                        alive.if_alive(|| {
                            subscribers.set(info.subscribers);
                            if info.active {
                                live_status.set(LiveStatus::Live);
                            }
                        });
                    }
                },
            );

            let on_update = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
                move |ev: web_sys::MessageEvent| {
                    let Some(text) = ev.data().as_string() else {
                        return;
                    };
                    if let Ok(status) = serde_json::from_str::<Status>(&text) {
                        apply_status.run(status);
                    }
                },
            );

            let on_delete = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
                move |ev: web_sys::MessageEvent| {
                    if let Some(text) = ev.data().as_string() {
                        apply_delete.run(text);
                    }
                },
            );

            let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                alive.if_alive(|| {
                    if !paused.get_untracked() {
                        live_status.set(LiveStatus::Connecting);
                    }
                });
            });

            let _ =
                es.add_event_listener_with_callback("status", on_status.as_ref().unchecked_ref());
            let _ =
                es.add_event_listener_with_callback("update", on_update.as_ref().unchecked_ref());
            let _ =
                es.add_event_listener_with_callback("delete", on_delete.as_ref().unchecked_ref());
            let _ = es.add_event_listener_with_callback("error", on_error.as_ref().unchecked_ref());

            // Keep closures alive for the lifetime of the EventSource and close cleanly on cleanup.
            let handle = StoredValue::new_local((es, on_status, on_update, on_delete, on_error));
            on_cleanup(move || {
                handle.with_value(|(es, _, _, _, _)| es.close());
                handle.dispose();
            });
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (&is_nodus, &live_status, &paused, &pending_new, &subscribers);
    }

    let load_older_host = StoredValue::new(host_key.clone());
    let load_older_ch = StoredValue::new(ch_key.clone());
    let load_older = move |_| {
        if loading_more.get_untracked() {
            return;
        }
        let Some(until) = next_until_id.get_untracked() else {
            return;
        };
        loading_more.set(true);
        let host = load_older_host.get_value();
        let ch = load_older_ch.get_value();
        spawn_local(async move {
            let res = remote_timeline::fetch_page(&host, &ch, Some(&until)).await;
            alive.if_alive(|| {
                loading_more.set(false);
                match res {
                    Ok(page) => {
                        next_until_id.set(page.next_until_id);
                        items.update(|list| {
                            for s in page.items {
                                if !list.iter().any(|cur| cur.id == s.id) {
                                    list.push(s);
                                }
                            }
                        });
                    }
                    Err(err) => error.set(Some(err)),
                }
            });
        });
    };

    let flush_pending = move |_| {
        let mut incoming = Vec::new();
        pending_new.update(|buf| {
            incoming = std::mem::take(buf);
        });
        items.update(|list| {
            for s in incoming.into_iter().rev() {
                if !list.iter().any(|cur| cur.id == s.id) {
                    list.insert(0, s);
                }
            }
            list.truncate(MAX_TIMELINE_ITEMS);
        });
        #[cfg(target_arch = "wasm32")]
        if let Some(w) = web_sys::window() {
            w.scroll_to_with_x_and_y(0.0, 0.0);
        }
    };

    let toggle_pin_host = StoredValue::new(host_key.clone());
    let toggle_pin_ch = StoredValue::new(ch_key.clone());
    let toggle_pin = move |_| {
        if pin_busy.get_untracked() {
            return;
        }
        pin_busy.set(true);
        let pinned = is_pinned.get_untracked();
        let path = path_for_pin.get_value();
        let host = toggle_pin_host.get_value();
        let ch = toggle_pin_ch.get_value();
        spawn_local(async move {
            let res = if pinned {
                remote_timeline::unpin_remote_timeline(&path).await
            } else {
                remote_timeline::pin_remote_timeline(&host, &ch, None).await
            };
            alive.if_alive(|| {
                pin_busy.set(false);
                if let Err(err) = res {
                    error.set(Some(err));
                }
            });
        });
    };

    let ch_links = [
        ("local", "Local"),
        ("hybrid", "Hybrid"),
        ("global", "Global"),
    ];
    let title = host_key.clone();
    let ch_for_tabs = ch_key.clone();
    let host_for_tabs = host_key.clone();

    view! {
        <section class="flex flex-col gap-3">
            <PageHeader
                title=title
                description="Shared live Misskey timeline streamed over one server WebSocket"
            />

            <div class="flex flex-wrap items-center gap-2">
                <div class="join">
                    {ch_links
                        .into_iter()
                        .map(|(slug, label)| {
                            let href = remote_timeline::route_path(&host_for_tabs, slug);
                            let active = ch_for_tabs == slug;
                            let class = if active {
                                "btn btn-sm join-item btn-active"
                            } else {
                                "btn btn-sm join-item btn-ghost"
                            };
                            view! {
                                <a class=class href=href>{label}</a>
                            }
                        })
                        .collect_view()}
                </div>

                {move || {
                    let (badge_class, label) = match live_status.get() {
                        LiveStatus::Live => ("badge badge-success badge-sm gap-1", "Live"),
                        LiveStatus::Connecting => ("badge badge-warning badge-sm gap-1", "Connecting"),
                        LiveStatus::Paused => ("badge badge-ghost badge-sm gap-1", "Paused"),
                        LiveStatus::Error => ("badge badge-error badge-sm gap-1", "Offline"),
                    };
                    let subs = subscribers.get();
                    let text = if subs > 0 && matches!(live_status.get(), LiveStatus::Live) {
                        format!("{label} · {subs}")
                    } else {
                        label.to_owned()
                    };
                    view! {
                        <span class=badge_class data-remote-live-status="">{text}</span>
                    }
                }}

                <button
                    type="button"
                    class="btn btn-outline btn-xs ml-auto"
                    on:click=move |_| paused.update(|p| *p = !*p)
                >
                    {move || if paused.get() { "Resume" } else { "Pause" }}
                </button>

                <button
                    type="button"
                    class="btn btn-outline btn-xs"
                    disabled=move || pin_busy.get()
                    on:click=toggle_pin
                >
                    {move || if is_pinned.get() { "Unpin" } else { "Pin to sidebar" }}
                </button>
            </div>

            {move || error.get().map(|err| view! {
                <div class="alert alert-warning text-sm">{err}</div>
            })}

            <Show when=move || !pending_new.with(Vec::is_empty)>
                <button
                    type="button"
                    class="btn btn-primary btn-sm w-full"
                    on:click=flush_pending
                >
                    {move || {
                        let count = pending_new.with(Vec::len);
                        format!("Show {count} new post{}", if count == 1 { "" } else { "s" })
                    }}
                </button>
            </Show>

            <Show
                when=move || !loading.get() || !items.with(Vec::is_empty)
                fallback=|| view! { <nodus_ui::StatusCardSkeletonList count=5/> }
            >
                <ul class="flex flex-col gap-3">
                    <For each=move || anchored_items.get() key=|status| status.id.clone() let:status>
                        <crate::routes::status::StatusCard
                            status=status
                            gallery=nodus_ui::media_grid::GalleryMode::Compact
                        />
                    </For>
                </ul>
            </Show>

            <Show when=move || next_until_id.get().is_some()>
                <button
                    type="button"
                    class="btn btn-outline btn-sm self-center"
                    disabled=move || loading_more.get()
                    on:click=load_older
                >
                    {move || if loading_more.get() { "Loading…" } else { "Load older" }}
                </button>
            </Show>
        </section>
    }
}
