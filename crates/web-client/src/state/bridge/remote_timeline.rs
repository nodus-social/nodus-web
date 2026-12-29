//! Client bridge for on-demand shared Misskey live timelines on a Nodus server.

use nodus_client_core::model::Status;
use nodus_client_core::rest::{HttpRequest, Method};
use nodus_protocol::rest::Transport as _;
use serde::Deserialize;

use super::{instance_transport, session_token, style};

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteTimelinePage {
    #[serde(default)]
    pub subscribers: usize,
    #[serde(default)]
    pub next_until_id: Option<String>,
    #[serde(default)]
    pub items: Vec<Status>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteStreamStatus {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub subscribers: usize,
}

/// Normalizes a Misskey live timeline channel slug (`local`, `hybrid`, or `global`).
pub fn normalize_channel(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "hybrid" | "social" => "hybrid",
        "global" => "global",
        _ => "local",
    }
}

/// Canonical app route path for a remote live timeline.
pub fn route_path(host: &str, channel: &str) -> String {
    let host = host.trim().to_ascii_lowercase();
    let ch = normalize_channel(channel);
    if ch == "local" {
        format!("/remote/{host}")
    } else {
        format!("/remote/{host}/{ch}")
    }
}

/// Default label shown in the customized sidebar for a pinned remote feed.
pub fn default_label(host: &str, channel: &str) -> String {
    let host = host.trim().to_ascii_lowercase();
    let ch = match normalize_channel(channel) {
        "hybrid" => "Hybrid",
        "global" => "Global",
        _ => "Local",
    };
    format!("{host} {ch}")
}

/// Fetches a page of synced posts from `/api/v1/nodus/remote-timeline`.
pub async fn fetch_page(
    host: &str,
    channel: &str,
    until_id: Option<&str>,
) -> Result<RemoteTimelinePage, String> {
    let Some(transport) = instance_transport() else {
        return Err(String::from(
            "Sign in to a Nodus instance to stream remote timelines.",
        ));
    };
    let mut query = format!(
        "/api/v1/nodus/remote-timeline?host={}&channel={}&limit=20",
        encode_query_value(host.trim()),
        normalize_channel(channel)
    );
    if let Some(until) = until_id.map(str::trim).filter(|s| !s.is_empty()) {
        query.push_str("&until_id=");
        query.push_str(&encode_query_value(until));
    }
    let url = transport.url(&query).map_err(|e| e.to_string())?;
    let req = HttpRequest {
        method: Method::Get,
        url,
        headers: vec![(
            String::from("Authorization"),
            format!("Bearer {}", transport.token().expose()),
        )],
        body: None,
    };
    let res = transport
        .transport()
        .send(req)
        .await
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&res.status) {
        let msg = String::from_utf8_lossy(&res.body);
        return Err(format!(
            "Could not load remote timeline ({}): {msg}",
            res.status
        ));
    }
    serde_json::from_slice(&res.body).map_err(|e| e.to_string())
}

/// Builds the SSE stream URL for `EventSource` (token travels in `access_token`).
pub fn stream_url(host: &str, channel: &str) -> Result<String, String> {
    let Some(transport) = instance_transport() else {
        return Err(String::from("No active Nodus connection."));
    };
    let Some(token) = session_token() else {
        return Err(String::from("No active session token."));
    };
    let path = format!(
        "/api/v1/nodus/remote-timeline/stream?host={}&channel={}&access_token={}",
        encode_query_value(host.trim()),
        normalize_channel(channel),
        encode_query_value(&token),
    );
    transport
        .url(&path)
        .map(|u| u.to_string())
        .map_err(|e| e.to_string())
}

/// Pins a remote live timeline into the user's synced `SessionStyle` navigation layout.
pub async fn pin_remote_timeline(
    host: &str,
    channel: &str,
    custom_label: Option<&str>,
) -> Result<(), String> {
    let clean_host = host
        .trim()
        .to_ascii_lowercase()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_owned();
    if clean_host.is_empty() || !clean_host.contains('.') || clean_host.contains('/') {
        return Err(String::from(
            "Enter a valid remote server host (for example misskey.io).",
        ));
    }
    let ch = normalize_channel(channel);
    let path = route_path(&clean_host, ch);
    let label = custom_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| default_label(&clean_host, ch), str::to_owned);
    let mut updated = leptos::prelude::GetUntracked::get_untracked(&style::active_style_signal());
    updated
        .nav
        .pin_favorite(&label, &path, nodus_ui::session_style::NavPlacement::Left)
        .map_err(str::to_owned)?;
    style::save_style(updated).await.map(|_| ())
}

/// Removes a pinned remote live timeline from the user's synced `SessionStyle` layout.
pub async fn unpin_remote_timeline(path: &str) -> Result<(), String> {
    let mut updated = leptos::prelude::GetUntracked::get_untracked(&style::active_style_signal());
    let ids: Vec<String> = updated
        .nav
        .items
        .iter()
        .filter(|item| item.path == path)
        .map(|item| item.id.clone())
        .collect();
    for id in ids {
        updated.nav.remove_item(&id);
    }
    style::save_style(updated).await.map(|_| ())
}

fn encode_query_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}
