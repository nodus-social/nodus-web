//! Multiplexed Nodus Client Sync v1 (`nodus.client_sync.v1`) WebSocket client.
//!
//! Keeps one shared `WebSocket` connection to `wss://<host>/api/v1/sync/ws` (with
//! `?access_token=...` when signed in, anonymous otherwise). Views acquire ref-counted
//! topic subscriptions via [`subscribe`], which sends `subscribe` on `0 -> 1` and
//! `unsubscribe` on `1 -> 0` when the returned [`UnsubscribeGuard`] is dropped.

use leptos::prelude::Callback;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Outbound command frames matching `nodus.client_sync.v1`.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ClientCommand {
    Hello {
        #[serde(skip_serializing_if = "Option::is_none")]
        session_id: Option<String>,
        last_seq: u64,
    },
    Subscribe {
        topics: Vec<String>,
    },
    Unsubscribe {
        topics: Vec<String>,
    },
    #[expect(dead_code, reason = "part of the wire contract")]
    Ping {
        ts: u64,
    },
    Pong {
        ts: u64,
    },
}

/// Inbound server frames matching `nodus.client_sync.v1`.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ServerFrame {
    Welcome {
        session_id: String,
        seq: u64,
        resumed: bool,
        #[serde(default)]
        #[expect(dead_code, reason = "part of the wire contract")]
        heartbeat_ms: u64,
        #[serde(default)]
        #[expect(dead_code, reason = "part of the wire contract")]
        max_topics: usize,
    },
    Subscribed {
        #[serde(default)]
        topics: Vec<String>,
    },
    Unsubscribed {
        #[serde(default)]
        #[expect(dead_code, reason = "part of the wire contract")]
        topics: Vec<String>,
    },
    Event {
        seq: u64,
        topic: String,
        kind: String,
        #[serde(default)]
        payload: Value,
    },
    Resync {
        topic: String,
        #[serde(default)]
        reason: String,
    },
    Ping {
        ts: u64,
    },
    Pong {
        #[expect(dead_code, reason = "part of the wire contract")]
        ts: u64,
    },
    Error {
        code: String,
        message: String,
    },
}

/// An event delivered to a topic subscriber.
#[derive(Debug, Clone)]
pub enum ClientSyncEvent {
    Event {
        #[expect(dead_code, reason = "part of the wire contract")]
        seq: u64,
        #[expect(dead_code, reason = "part of the wire contract")]
        topic: String,
        kind: String,
        payload: Value,
    },
    Resync {
        #[expect(dead_code, reason = "part of the wire contract")]
        topic: String,
        #[expect(dead_code, reason = "part of the wire contract")]
        reason: String,
    },
}

/// Connection state exposed to views that support graceful SSE fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientSyncState {
    Idle,
    Connecting,
    Open,
    Fallback,
}

/// RAII guard that releases a ref-counted topic subscription on drop.
#[derive(Debug)]
pub struct UnsubscribeGuard {
    topic: String,
    id: u64,
    active: bool,
}

impl UnsubscribeGuard {
    /// Explicitly releases the subscription immediately.
    pub fn unsubscribe(&mut self) {
        if self.active {
            self.active = false;
            #[cfg(target_arch = "wasm32")]
            imp::unsubscribe(&self.topic, self.id);
        }
    }
}

impl Drop for UnsubscribeGuard {
    fn drop(&mut self) {
        self.unsubscribe();
    }
}

/// Creates app-lifetime reactive state before the first mount.
pub fn install() {
    #[cfg(target_arch = "wasm32")]
    imp::install();
}

/// Reactive state of the shared WebSocket connection.
#[must_use]
pub fn state() -> leptos::prelude::Signal<ClientSyncState> {
    #[cfg(target_arch = "wasm32")]
    {
        imp::state()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        leptos::prelude::Signal::stored(ClientSyncState::Idle)
    }
}

/// Subscribes to `topic` with ref-counting; drops send `unsubscribe` on `1 -> 0`.
pub fn subscribe(topic: String, on_event: Callback<ClientSyncEvent>) -> UnsubscribeGuard {
    #[cfg(target_arch = "wasm32")]
    {
        imp::subscribe(topic, on_event)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = on_event;
        UnsubscribeGuard {
            topic,
            id: 0,
            active: false,
        }
    }
}

/// Drops the current socket and resets session state (e.g., on sign-out/switch).
pub fn reset() {
    #[cfg(target_arch = "wasm32")]
    imp::reset();
}

#[cfg(test)]
pub fn ensure_connected() {
    #[cfg(target_arch = "wasm32")]
    imp::ensure_connected();
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use std::cell::{Cell, RefCell};
    use std::collections::{HashMap, HashSet};

    use gloo_timers::future::TimeoutFuture;
    use leptos::prelude::{
        Callable as _, Callback, GetUntracked as _, RwSignal, Signal, Update as _,
    };
    use nodus_client_core::model::Status;
    use nodus_client_sdk::{Command, Timeline};
    use serde_json::Value;
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen_futures::spawn_local;
    use web_sys::{CloseEvent, Event, MessageEvent, WebSocket};

    use super::{ClientCommand, ClientSyncEvent, ClientSyncState, ServerFrame, UnsubscribeGuard};
    use crate::state::bridge::{
        api_base, dispatch, dynamic, instance_transport, session_token, stream, timeline,
    };

    /// Exponential reconnect backoff: 1s -> 2s -> 4s -> 8s -> 15s.
    const RECONNECT_BACKOFF_MS: &[u32] = &[1_000, 2_000, 4_000, 8_000, 15_000];

    struct SocketHandle {
        ws: WebSocket,
        token_key: String,
        generation: u64,
        _on_open: Closure<dyn FnMut(Event)>,
        _on_message: Closure<dyn FnMut(MessageEvent)>,
        _on_error: Closure<dyn FnMut(Event)>,
        _on_close: Closure<dyn FnMut(CloseEvent)>,
    }

    impl SocketHandle {
        fn close(self) {
            self.ws.set_onopen(None);
            self.ws.set_onmessage(None);
            self.ws.set_onerror(None);
            self.ws.set_onclose(None);
            let _ = self.ws.close();
        }
    }

    type TopicSubscribers = HashMap<String, Vec<(u64, Callback<ClientSyncEvent>)>>;

    thread_local! {
        static STATE: RefCell<Option<RwSignal<ClientSyncState>>> = const { RefCell::new(None) };
        static SOCKET: RefCell<Option<SocketHandle>> = const { RefCell::new(None) };
        static GENERATION: Cell<u64> = const { Cell::new(0) };
        static RETRYING: Cell<bool> = const { Cell::new(false) };
        static ATTEMPT: Cell<u32> = const { Cell::new(0) };
        static SESSION_ID: RefCell<Option<String>> = const { RefCell::new(None) };
        static LAST_SEQ: Cell<u64> = const { Cell::new(0) };
        static WELCOMED: Cell<bool> = const { Cell::new(false) };
        static NEXT_ID: Cell<u64> = const { Cell::new(1) };
        static SUBSCRIBERS: RefCell<TopicSubscribers> = RefCell::new(HashMap::new());
        static SERVER_SUBSCRIBED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    }

    pub(super) fn install() {
        STATE.with_borrow_mut(|slot| {
            if slot.is_none() {
                *slot = Some(RwSignal::new(ClientSyncState::Idle));
            }
        });
    }

    fn state_signal() -> RwSignal<ClientSyncState> {
        STATE
            .with_borrow(|slot| *slot)
            .expect("client_sync::install() must run before using state()")
    }

    fn set_state(next: ClientSyncState) {
        let sig = state_signal();
        if sig.get_untracked() != next {
            let _ = sig.try_update(|current| *current = next);
        }
    }

    pub(super) fn state() -> Signal<ClientSyncState> {
        Signal::from(state_signal())
    }

    fn active_token_key() -> String {
        session_token().unwrap_or_default()
    }

    fn ws_url() -> Option<String> {
        let mut url = if let Some(transport) = instance_transport() {
            transport.url("/api/v1/sync/ws").ok()?
        } else {
            api_base()?.join("/api/v1/sync/ws").ok()?
        };
        let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
        let _ = url.set_scheme(scheme);
        let token = active_token_key();
        if !token.is_empty() {
            url.query_pairs_mut().append_pair("access_token", &token);
        }
        Some(url.to_string())
    }

    fn send_command(cmd: &ClientCommand) -> bool {
        let Ok(text) = serde_json::to_string(cmd) else {
            return false;
        };
        SOCKET.with_borrow(|slot| {
            let Some(handle) = slot.as_ref() else {
                return false;
            };
            if handle.ws.ready_state() != WebSocket::OPEN {
                return false;
            }
            handle.ws.send_with_str(&text).is_ok()
        })
    }

    fn has_active_topics() -> bool {
        SUBSCRIBERS.with_borrow(|map| !map.is_empty())
    }

    fn active_topics() -> Vec<String> {
        SUBSCRIBERS.with_borrow(|map| map.keys().cloned().collect())
    }

    pub(super) fn subscribe(
        topic: String,
        on_event: Callback<ClientSyncEvent>,
    ) -> UnsubscribeGuard {
        let id = NEXT_ID.get();
        NEXT_ID.set(id.wrapping_add(1));
        let became_active = SUBSCRIBERS.with_borrow_mut(|map| {
            let entry = map.entry(topic.clone()).or_default();
            let first = entry.is_empty();
            entry.push((id, on_event));
            first
        });
        ensure_connected();
        if became_active
            && WELCOMED.get()
            && send_command(&ClientCommand::Subscribe {
                topics: vec![topic.clone()],
            })
        {
            SERVER_SUBSCRIBED.with_borrow_mut(|set| {
                set.insert(topic.clone());
            });
        }
        UnsubscribeGuard {
            topic,
            id,
            active: true,
        }
    }

    pub(super) fn unsubscribe(topic: &str, id: u64) {
        let became_empty = SUBSCRIBERS.with_borrow_mut(|map| {
            let Some(entry) = map.get_mut(topic) else {
                return false;
            };
            entry.retain(|(held, _)| *held != id);
            if entry.is_empty() {
                map.remove(topic);
                true
            } else {
                false
            }
        });
        if became_empty {
            SERVER_SUBSCRIBED.with_borrow_mut(|set| {
                set.remove(topic);
            });
            if WELCOMED.get() {
                let _ = send_command(&ClientCommand::Unsubscribe {
                    topics: vec![topic.to_owned()],
                });
            }
        }
    }

    pub(super) fn reset() {
        GENERATION.set(GENERATION.get().wrapping_add(1));
        WELCOMED.set(false);
        RETRYING.set(false);
        ATTEMPT.set(0);
        SESSION_ID.with_borrow_mut(|slot| *slot = None);
        LAST_SEQ.set(0);
        SERVER_SUBSCRIBED.with_borrow_mut(HashSet::clear);
        if let Some(handle) = SOCKET.with_borrow_mut(Option::take) {
            handle.close();
        }
        set_state(ClientSyncState::Idle);
    }

    pub(super) fn ensure_connected() {
        let token_key = active_token_key();
        let needs_reconnect = SOCKET.with_borrow(|slot| match slot.as_ref() {
            None => true,
            Some(handle) => {
                handle.token_key != token_key
                    || matches!(
                        handle.ws.ready_state(),
                        WebSocket::CLOSING | WebSocket::CLOSED
                    )
            }
        });
        if !needs_reconnect {
            return;
        }
        let token_changed = SOCKET.with_borrow(|slot| {
            slot.as_ref()
                .is_some_and(|handle| handle.token_key != token_key)
        });
        if token_changed {
            SESSION_ID.with_borrow_mut(|slot| *slot = None);
            LAST_SEQ.set(0);
        }
        connect(token_key);
    }

    fn connect(token_key: String) {
        let Some(url) = ws_url() else {
            set_state(ClientSyncState::Fallback);
            return;
        };
        let generation = GENERATION.get().wrapping_add(1);
        GENERATION.set(generation);
        WELCOMED.set(false);
        RETRYING.set(false);
        SERVER_SUBSCRIBED.with_borrow_mut(HashSet::clear);

        if let Some(previous) = SOCKET.with_borrow_mut(Option::take) {
            previous.close();
        }

        let Ok(ws) = WebSocket::new(&url) else {
            set_state(ClientSyncState::Fallback);
            schedule_reconnect(generation);
            return;
        };

        set_state(ClientSyncState::Connecting);

        let on_open = Closure::<dyn FnMut(Event)>::new(move |_| {
            if GENERATION.get() != generation {
                return;
            }
            let hello = ClientCommand::Hello {
                session_id: SESSION_ID.with_borrow(Clone::clone),
                last_seq: LAST_SEQ.get(),
            };
            let _ = send_command(&hello);
        });

        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| {
            if GENERATION.get() != generation {
                return;
            }
            let Some(text) = ev.data().as_string() else {
                return;
            };
            let Ok(frame) = serde_json::from_str::<ServerFrame>(&text) else {
                return;
            };
            handle_frame(frame);
        });

        let on_error = Closure::<dyn FnMut(Event)>::new(move |_| {
            if GENERATION.get() != generation {
                return;
            }
            if !WELCOMED.get() {
                set_state(ClientSyncState::Fallback);
            }
        });

        let on_close = Closure::<dyn FnMut(CloseEvent)>::new(move |_| {
            if GENERATION.get() != generation {
                return;
            }
            let was_welcomed = WELCOMED.replace(false);
            SERVER_SUBSCRIBED.with_borrow_mut(HashSet::clear);
            SOCKET.with_borrow_mut(|slot| {
                if slot.as_ref().is_some_and(|h| h.generation == generation) {
                    *slot = None;
                }
            });
            set_state(if was_welcomed {
                ClientSyncState::Connecting
            } else {
                ClientSyncState::Fallback
            });
            if has_active_topics() {
                schedule_reconnect(generation);
            }
        });

        ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
        ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        ws.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));

        SOCKET.with_borrow_mut(|slot| {
            *slot = Some(SocketHandle {
                ws,
                token_key,
                generation,
                _on_open: on_open,
                _on_message: on_message,
                _on_error: on_error,
                _on_close: on_close,
            });
        });
    }

    fn schedule_reconnect(closed_generation: u64) {
        if RETRYING.replace(true) {
            return;
        }
        let attempt = ATTEMPT.get();
        let delay_ms = RECONNECT_BACKOFF_MS[usize::try_from(attempt)
            .unwrap_or(RECONNECT_BACKOFF_MS.len() - 1)
            .min(RECONNECT_BACKOFF_MS.len() - 1)];
        ATTEMPT.set(attempt.saturating_add(1));

        spawn_local(async move {
            TimeoutFuture::new(delay_ms).await;
            RETRYING.set(false);
            if GENERATION.get() != closed_generation {
                return;
            }
            if has_active_topics() {
                ensure_connected();
            }
        });
    }

    fn handle_frame(frame: ServerFrame) {
        match frame {
            ServerFrame::Welcome {
                session_id,
                seq,
                resumed,
                ..
            } => {
                SESSION_ID.with_borrow_mut(|slot| *slot = Some(session_id));
                if resumed {
                    LAST_SEQ.set(LAST_SEQ.get().max(seq));
                } else {
                    LAST_SEQ.set(seq);
                    SERVER_SUBSCRIBED.with_borrow_mut(HashSet::clear);
                }
                WELCOMED.set(true);
                ATTEMPT.set(0);
                set_state(ClientSyncState::Open);

                let to_sub: Vec<String> = active_topics()
                    .into_iter()
                    .filter(|topic| SERVER_SUBSCRIBED.with_borrow(|set| !set.contains(topic)))
                    .collect();
                if !to_sub.is_empty()
                    && send_command(&ClientCommand::Subscribe {
                        topics: to_sub.clone(),
                    })
                {
                    SERVER_SUBSCRIBED.with_borrow_mut(|set| {
                        for topic in to_sub {
                            set.insert(topic);
                        }
                    });
                }
            }
            ServerFrame::Subscribed { topics } => {
                SERVER_SUBSCRIBED.with_borrow_mut(|set| {
                    for topic in topics {
                        set.insert(topic);
                    }
                });
            }
            ServerFrame::Unsubscribed { .. } => {}
            ServerFrame::Event {
                seq,
                topic,
                kind,
                payload,
            } => {
                if seq > LAST_SEQ.get() {
                    LAST_SEQ.set(seq);
                }
                handle_builtin_event(&topic, &kind, &payload);
                notify_topic(
                    &topic,
                    ClientSyncEvent::Event {
                        seq,
                        topic: topic.clone(),
                        kind,
                        payload,
                    },
                );
            }
            ServerFrame::Resync { topic, reason } => {
                if let Some(account_id) = topic.strip_prefix("account:") {
                    refresh_account_if_empty(account_id);
                }
                notify_topic(
                    &topic,
                    ClientSyncEvent::Resync {
                        topic: topic.clone(),
                        reason,
                    },
                );
            }
            ServerFrame::Ping { ts } => {
                let _ = send_command(&ClientCommand::Pong { ts });
            }
            ServerFrame::Pong { .. } => {}
            ServerFrame::Error { code, message } => {
                web_sys::console::warn_1(
                    &format!("nodus client_sync error [{code}]: {message}").into(),
                );
            }
        }
    }

    fn handle_builtin_event(topic: &str, kind: &str, payload: &Value) {
        match kind {
            "backfill.done" => {
                if let Some(account_id) = topic.strip_prefix("account:") {
                    let changed = dynamic::remember_account_pending(account_id, false);
                    if changed {
                        refresh_account_if_empty(account_id);
                    }
                }
            }
            "status.upsert" => {
                let raw = payload.get("status").unwrap_or(payload);
                if let Ok(status) = serde_json::from_value::<Status>(raw.clone()) {
                    if let Some(account_id) = topic.strip_prefix("account:") {
                        timeline::append_status(
                            Timeline::Account(account_id.to_owned()),
                            None,
                            status.clone(),
                        );
                    } else {
                        timeline::upsert(vec![status.clone()]);
                    }
                    stream::notify_updates(status);
                }
            }
            "status.delete" => {
                let id = payload
                    .as_str()
                    .or_else(|| payload.get("id").and_then(Value::as_str));
                if let Some(id) = id {
                    let id = id.trim();
                    if !id.is_empty() {
                        dispatch(Command::StatusRemoved(id.to_owned()));
                    }
                }
            }
            _ => {}
        }
    }

    fn refresh_account_if_empty(account_id: &str) {
        let which = Timeline::Account(account_id.to_owned());
        if timeline::read(which.clone(), None).0.is_empty() {
            spawn_local(async move {
                let _ = timeline::refresh(which, None).await;
            });
        }
    }

    fn notify_topic(topic: &str, event: ClientSyncEvent) {
        let listeners: Vec<Callback<ClientSyncEvent>> = SUBSCRIBERS.with_borrow(|map| {
            map.get(topic)
                .map(|list| list.iter().map(|(_, cb)| *cb).collect())
                .unwrap_or_default()
        });
        for listener in listeners {
            let _ = listener.try_run(event.clone());
        }
    }
}
