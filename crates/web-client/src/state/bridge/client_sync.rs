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
        #[serde(default)]
        topic: Option<String>,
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
        topic: Option<String>,
        #[expect(dead_code, reason = "part of the wire contract")]
        reason: String,
    },
}

/// Sequence progress tracked across reconnects.
///
/// `applied` is the highest Event frame actually handled; `server` is the sequence the
/// latest Welcome reported. A resumed handshake must not advance `applied` before its
/// replay frames are applied, or a disconnect mid-replay would skip the unapplied ones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SyncSeq {
    applied: u64,
    server: u64,
}

/// Whether a client-sync frame asks a subscribed screen to reload its data.
///
/// Live `status.upsert`/`status.delete` frames are already applied by the bridge's stream
/// and SDK stores; `backfill.done` and a recovery `resync` are the frames that mean a
/// screen's held rows may be stale after background work.
#[must_use]
pub fn triggers_refresh(event: &ClientSyncEvent) -> bool {
    match event {
        ClientSyncEvent::Event { kind, .. } => kind == "backfill.done",
        ClientSyncEvent::Resync { .. } => true,
    }
}

impl SyncSeq {
    const fn new() -> Self {
        Self {
            applied: 0,
            server: 0,
        }
    }

    fn on_welcome(&mut self, resumed: bool, seq: u64) {
        self.server = seq;
        if !resumed {
            self.applied = seq;
        }
    }

    fn on_event(&mut self, seq: u64) {
        if seq > self.applied {
            self.applied = seq;
        }
    }

    fn on_full_resync(&mut self) {
        self.applied = self.server;
    }

    const fn last_seq(self) -> u64 {
        self.applied
    }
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
    use nodus_client_sdk::page::PageKind;
    use nodus_client_sdk::{Command, Timeline};
    use serde_json::Value;
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen_futures::spawn_local;
    use web_sys::{CloseEvent, Event, MessageEvent, WebSocket};

    use super::{
        ClientCommand, ClientSyncEvent, ClientSyncState, ServerFrame, SyncSeq, UnsubscribeGuard,
    };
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
        static LAST_SEQ: Cell<SyncSeq> = const { Cell::new(SyncSeq::new()) };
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
        LAST_SEQ.set(SyncSeq::new());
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
            LAST_SEQ.set(SyncSeq::new());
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
                last_seq: LAST_SEQ.get().last_seq(),
            };
            let _ = send_command(&hello);
        });

        let mut last_decode_warning: Option<String> = None;
        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| {
            if GENERATION.get() != generation {
                return;
            }
            let Some(text) = ev.data().as_string() else {
                return;
            };
            let frame = match serde_json::from_str::<ServerFrame>(&text) {
                Ok(frame) => frame,
                Err(error) => {
                    let message = error.to_string();
                    if last_decode_warning.as_deref() != Some(message.as_str()) {
                        web_sys::console::warn_1(
                            &format!("nodus client_sync: cannot decode frame: {message}").into(),
                        );
                        last_decode_warning = Some(message);
                    }
                    return;
                }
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
                let mut seq_state = LAST_SEQ.get();
                seq_state.on_welcome(resumed, seq);
                LAST_SEQ.set(seq_state);
                if !resumed {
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
                let mut seq_state = LAST_SEQ.get();
                seq_state.on_event(seq);
                LAST_SEQ.set(seq_state);
            }
            ServerFrame::Resync { topic, reason } => handle_resync(topic, reason),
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

    fn handle_resync(topic: Option<String>, reason: String) {
        if let Some(topic) = topic {
            if let Some(account_id) = topic.strip_prefix("account:") {
                refresh_account_if_empty(account_id);
            }
            notify_topic(
                &topic,
                ClientSyncEvent::Resync {
                    topic: Some(topic.clone()),
                    reason,
                },
            );
            return;
        }
        // The server could not replay the gap for this whole session, so treat every
        // live subscriber as needing a refresh and stale the event-fed pages.
        let mut seq_state = LAST_SEQ.get();
        seq_state.on_full_resync();
        LAST_SEQ.set(seq_state);
        for topic in active_topics() {
            if let Some(account_id) = topic.strip_prefix("account:") {
                refresh_account_if_empty(account_id);
            }
        }
        dispatch(Command::PageStale {
            kind: PageKind::Notifications,
        });
        dispatch(Command::PageStale {
            kind: PageKind::Conversations,
        });
        notify_all(ClientSyncEvent::Resync {
            topic: None,
            reason,
        });
    }

    fn handle_builtin_event(topic: &str, kind: &str, payload: &Value) {
        match kind {
            "backfill.done" => {
                if let Some(account_id) = topic.strip_prefix("account:") {
                    let changed = dynamic::remember_account_pending(account_id, false);
                    if changed {
                        refresh_account_if_empty(account_id);
                    }
                } else if let Some(thread_id) = topic.strip_prefix("thread:") {
                    let _ = dynamic::mark_thread_backfill_done(thread_id);
                }
            }
            "status.upsert" => {
                let raw = payload.get("status").unwrap_or(payload);
                if let Ok(status) = serde_json::from_value::<Status>(raw.clone()) {
                    // Backfill emits one upsert per historical status. Splice only the
                    // entity/cache copy; the account timeline is owned by page reads, so
                    // history cannot accumulate into it or move its cursor.
                    timeline::upsert(vec![status.clone()]);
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

    fn notify_all(event: ClientSyncEvent) {
        let listeners: Vec<Callback<ClientSyncEvent>> = SUBSCRIBERS.with_borrow(|map| {
            map.values()
                .flat_map(|list| list.iter().map(|(_, cb)| *cb))
                .collect()
        });
        for listener in listeners {
            let _ = listener.try_run(event.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ClientCommand, ClientSyncEvent, ServerFrame, SyncSeq, triggers_refresh};

    #[test]
    fn backfill_done_and_resync_trigger_refresh_but_other_events_do_not() {
        let done = ClientSyncEvent::Event {
            seq: 1,
            topic: "thread:10".to_owned(),
            kind: "backfill.done".to_owned(),
            payload: serde_json::json!({ "topic": "thread:10" }),
        };
        assert!(triggers_refresh(&done));
        let upsert = ClientSyncEvent::Event {
            seq: 2,
            topic: "thread:10".to_owned(),
            kind: "status.upsert".to_owned(),
            payload: serde_json::json!({}),
        };
        assert!(!triggers_refresh(&upsert));
        let resync = ClientSyncEvent::Resync {
            topic: Some("thread:10".to_owned()),
            reason: "buffer_expired".to_owned(),
        };
        assert!(triggers_refresh(&resync));
    }

    #[test]
    fn resync_frames_decode_topic_and_session_wire_shapes() {
        let topic: ServerFrame = serde_json::from_str(
            r#"{"op":"resync","topic":"account:01abc","reason":"buffer_expired"}"#,
        )
        .expect("topic resync decodes");
        match topic {
            ServerFrame::Resync {
                topic: Some(topic),
                reason,
            } => {
                assert_eq!(topic, "account:01abc");
                assert_eq!(reason, "buffer_expired");
            }
            other => panic!("expected topic resync, got {other:?}"),
        }

        let session: ServerFrame =
            serde_json::from_str(r#"{"op":"resync","reason":"buffer_expired"}"#)
                .expect("session resync decodes");
        match session {
            ServerFrame::Resync {
                topic: None,
                reason,
            } => assert_eq!(reason, "buffer_expired"),
            other => panic!("expected session resync, got {other:?}"),
        }
    }

    #[test]
    fn resumed_welcome_does_not_skip_unapplied_replay_events() {
        let mut seq = SyncSeq::new();
        seq.on_welcome(false, 0);
        seq.on_event(6);
        assert_eq!(seq.last_seq(), 6);

        seq.on_welcome(true, 10);
        assert_eq!(seq.last_seq(), 6, "a resumed welcome advances nothing");
        seq.on_event(7);
        seq.on_event(8);
        assert_eq!(seq.last_seq(), 8);

        seq.on_welcome(true, 10);
        assert_eq!(
            seq.last_seq(),
            8,
            "disconnecting before 9 and 10 keeps the applied cursor at 8"
        );
        let hello = serde_json::to_string(&ClientCommand::Hello {
            session_id: Some("session-1".to_owned()),
            last_seq: seq.last_seq(),
        })
        .expect("hello serializes");
        assert_eq!(
            hello,
            r#"{"op":"hello","session_id":"session-1","last_seq":8}"#
        );
    }

    #[test]
    fn resumed_welcome_with_no_replay_events_keeps_previous_cursor() {
        let mut seq = SyncSeq::new();
        seq.on_welcome(false, 0);
        seq.on_event(5);
        seq.on_welcome(true, 10);
        assert_eq!(seq.last_seq(), 5);
    }

    #[test]
    fn fresh_welcome_accepts_initial_events_and_full_resync_takes_server_seq() {
        let mut seq = SyncSeq::new();
        seq.on_welcome(false, 0);
        seq.on_event(1);
        seq.on_event(2);
        assert_eq!(seq.last_seq(), 2);

        seq.on_welcome(true, 10);
        seq.on_full_resync();
        assert_eq!(seq.last_seq(), 10);
    }
}
