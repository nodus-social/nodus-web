//! Nodus-native profile social preferences (`is_cat`, online status, follows privacy,
//! avatar decorations), personal custom emojis, and presence heartbeat.

use leptos::prelude::GetUntracked as _;
use nodus_client_core::model::AvatarDecoration;
use nodus_client_core::rest::{HttpRequest, Method};
use nodus_protocol::rest::Transport as _;
use serde::{Deserialize, Serialize};

use super::instance_transport;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SocialPreferences {
    #[serde(default)]
    pub is_cat: bool,
    #[serde(default = "default_public")]
    pub online_status_visibility: String,
    #[serde(default = "default_public")]
    pub followers_visibility: String,
    #[serde(default = "default_public")]
    pub following_visibility: String,
    #[serde(default)]
    pub avatar_decorations: Vec<AvatarDecoration>,
}

fn default_public() -> String {
    String::from("public")
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserEmoji {
    pub shortcode: String,
    pub url: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub visible_in_picker: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserEmojiList {
    pub limit: i64,
    pub used: usize,
    pub emojis: Vec<UserEmoji>,
}

fn is_nodus() -> bool {
    matches!(
        super::provider::protocol().get_untracked(),
        nodus_client_sdk::Protocol::Nodus
    )
}

fn auth_headers(json: bool) -> Result<Vec<(String, String)>, String> {
    let Some(transport) = instance_transport() else {
        return Err(String::from("No active instance connection."));
    };
    let mut headers = vec![(
        String::from("Authorization"),
        format!("Bearer {}", transport.token().expose()),
    )];
    if json {
        headers.push((
            String::from("Content-Type"),
            String::from("application/json"),
        ));
    }
    Ok(headers)
}

/// Sends a lightweight presence heartbeat so local Nodus users stay marked `online`.
pub async fn ping_presence() {
    if !is_nodus() {
        return;
    }
    let Some(transport) = instance_transport() else {
        return;
    };
    let Ok(url) = transport.url("/api/v1/nodus/presence") else {
        return;
    };
    let req = HttpRequest {
        method: Method::Post,
        url,
        headers: vec![(
            String::from("Authorization"),
            format!("Bearer {}", transport.token().expose()),
        )],
        body: None,
    };
    let _ = transport.transport().send(req).await;
}

/// Loads the signed-in user's Nodus social/privacy preferences and avatar decorations.
pub async fn fetch_social() -> Result<SocialPreferences, String> {
    if !is_nodus() {
        return Err(String::from("Not a Nodus instance."));
    }
    let Some(transport) = instance_transport() else {
        return Err(String::from("No active instance connection."));
    };
    let url = transport
        .url("/api/v1/nodus/social")
        .map_err(|e| e.to_string())?;
    let req = HttpRequest {
        method: Method::Get,
        url,
        headers: auth_headers(false)?,
        body: None,
    };
    let res = transport
        .transport()
        .send(req)
        .await
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&res.status) {
        return Err(format!("Could not load social settings ({}).", res.status));
    }
    serde_json::from_slice(&res.body).map_err(|e| e.to_string())
}

/// Saves the signed-in user's Nodus social/privacy preferences and avatar decorations.
pub async fn save_social(prefs: &SocialPreferences) -> Result<SocialPreferences, String> {
    let Some(transport) = instance_transport() else {
        return Err(String::from("No active instance connection."));
    };
    let url = transport
        .url("/api/v1/nodus/social")
        .map_err(|e| e.to_string())?;
    let body = serde_json::to_vec(prefs).map_err(|e| e.to_string())?;
    let req = HttpRequest {
        method: Method::Patch,
        url,
        headers: auth_headers(true)?,
        body: Some(body),
    };
    let res = transport
        .transport()
        .send(req)
        .await
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&res.status) {
        return Err(format!("Could not save social settings ({}).", res.status));
    }
    serde_json::from_slice(&res.body).map_err(|e| e.to_string())
}

/// Lists the signed-in user's personal custom emojis and their per-user limit.
pub async fn fetch_user_emojis() -> Result<UserEmojiList, String> {
    if !is_nodus() {
        return Err(String::from("Not a Nodus instance."));
    }
    let Some(transport) = instance_transport() else {
        return Err(String::from("No active instance connection."));
    };
    let url = transport
        .url("/api/v1/nodus/emojis")
        .map_err(|e| e.to_string())?;
    let req = HttpRequest {
        method: Method::Get,
        url,
        headers: auth_headers(false)?,
        body: None,
    };
    let res = transport
        .transport()
        .send(req)
        .await
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&res.status) {
        return Err(format!("Could not load personal emojis ({}).", res.status));
    }
    serde_json::from_slice(&res.body).map_err(|e| e.to_string())
}

/// Adds one personal custom emoji.
pub async fn add_user_emoji(shortcode: &str, url: &str) -> Result<UserEmoji, String> {
    let Some(transport) = instance_transport() else {
        return Err(String::from("No active instance connection."));
    };
    let endpoint = transport
        .url("/api/v1/nodus/emojis")
        .map_err(|e| e.to_string())?;
    let body = serde_json::to_vec(&serde_json::json!({
        "shortcode": shortcode.trim().trim_matches(':'),
        "url": url.trim(),
    }))
    .map_err(|e| e.to_string())?;
    let req = HttpRequest {
        method: Method::Post,
        url: endpoint,
        headers: auth_headers(true)?,
        body: Some(body),
    };
    let res = transport
        .transport()
        .send(req)
        .await
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&res.status) {
        let msg = String::from_utf8_lossy(&res.body);
        return Err(format!("Could not add emoji ({}): {msg}", res.status));
    }
    serde_json::from_slice(&res.body).map_err(|e| e.to_string())
}

/// Deletes one personal custom emoji.
pub async fn delete_user_emoji(shortcode: &str) -> Result<(), String> {
    let Some(transport) = instance_transport() else {
        return Err(String::from("No active instance connection."));
    };
    let path = format!(
        "/api/v1/nodus/emojis/{}",
        shortcode.trim().trim_matches(':')
    );
    let endpoint = transport.url(&path).map_err(|e| e.to_string())?;
    let req = HttpRequest {
        method: Method::Delete,
        url: endpoint,
        headers: auth_headers(false)?,
        body: None,
    };
    let res = transport
        .transport()
        .send(req)
        .await
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&res.status) {
        return Err(format!("Could not delete emoji ({}).", res.status));
    }
    Ok(())
}

/// Starts a single periodic presence heartbeat (every 2 minutes while the tab is visible).
pub fn install_presence_heartbeat() {
    #[cfg(target_arch = "wasm32")]
    {
        use std::cell::Cell;
        use wasm_bindgen::JsCast as _;
        use wasm_bindgen::closure::Closure;

        thread_local! {
            static INSTALLED: Cell<bool> = const { Cell::new(false) };
            static TIMER: std::cell::RefCell<Option<Closure<dyn FnMut()>>> = const { std::cell::RefCell::new(None) };
        }
        if INSTALLED.with(Cell::get) {
            return;
        }
        INSTALLED.with(|flag| flag.set(true));

        let ping_if_visible = || {
            let visible = web_sys::window()
                .and_then(|w| w.document())
                .is_some_and(|d| {
                    js_sys::Reflect::get(&d, &"visibilityState".into())
                        .ok()
                        .and_then(|v| v.as_string())
                        .as_deref()
                        == Some("visible")
                });
            if visible {
                leptos::task::spawn_local(ping_presence());
            }
        };
        ping_if_visible();
        if let Some(window) = web_sys::window() {
            let cb = Closure::<dyn FnMut()>::new(ping_if_visible);
            let _ = window.set_interval_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                120_000,
            );
            TIMER.with_borrow_mut(|slot| *slot = Some(cb));
        }
    }
}
