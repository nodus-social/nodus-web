//! Ask the recommender to crawl what the reader just opened.

use std::cell::RefCell;
use std::collections::HashSet;

use gloo_net::http::Request;
use leptos::prelude::GetUntracked as _;
use wasm_bindgen_futures::spawn_local;

use crate::state::bridge::{session_token, with_sdk};

thread_local! {
    /// URLs already sent to the user's home Mastodon instance for `resolve=true` in this
    /// session, so repeated visits do not hammer `/api/v2/search`.
    static HYDRATED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Records a status or profile visit as backfill work.
///
/// Only a signed-in reader has an instance to record the visit on: the browse endpoint
/// needs a token, so an anonymous public page must not send one. It used to, and every
/// visitor's first load logged a `400` for a request whose answer was discarded.
pub fn request(kind: &'static str, host: String, id: String, acct: Option<String>) {
    // Only send `/api/v1/browse` for Nodus sessions with the recommender enabled;
    // never forward a remote Mastodon/Misskey bearer token to the hosting origin.
    if !super::supports_extensions().get_untracked()
        || !crate::state::bridge::feature("feed_accounts").get_untracked()
    {
        return;
    }
    let Some(token) = session_token() else {
        return;
    };
    if host.trim().is_empty() || id.trim().is_empty() {
        return;
    }
    let key = format!("browse:{kind}:{host}:{id}");
    let fresh = HYDRATED.with_borrow_mut(|seen| {
        if seen.len() > 512 {
            seen.clear();
        }
        seen.insert(key)
    });
    if !fresh {
        return;
    }
    let body = serde_json::json!({
        "kind": kind,
        "host": host,
        "id": id,
        "acct": acct,
    });
    let Ok(request) = Request::post("/api/v1/browse")
        .header("content-type", "application/json")
        .header("authorization", &format!("Bearer {token}"))
        .body(body.to_string())
    else {
        return;
    };
    spawn_local(async move {
        let _ = request.send().await;
    });
}

/// Ask the reader's own server to pull this URL over ActivityPub using the best
/// compatibility endpoint for the active protocol (`POST /api/ap/show` on Misskey,
/// `GET /api/v2/search?resolve=true` on Mastodon/Pleroma/GoToSocial/Nodus).
pub fn hydrate(url: String) {
    let Some(host) = with_sdk(|sdk| sdk.state().session.get().map(|session| session.host)) else {
        return;
    };
    let Some(token) = session_token() else {
        return;
    };
    let fresh = HYDRATED.with_borrow_mut(|seen| {
        if seen.len() > 512 {
            seen.clear();
        }
        seen.insert(url.clone())
    });
    if !fresh {
        return;
    }
    let protocol = super::provider::protocol().get_untracked();
    if protocol == nodus_client_sdk::protocol::Protocol::Misskey {
        let body = serde_json::json!({ "i": token, "uri": url });
        let Ok(request) = Request::post(&format!("https://{host}/api/ap/show"))
            .header("content-type", "application/json")
            .body(body.to_string())
        else {
            return;
        };
        spawn_local(async move {
            let _ = request.send().await;
        });
        return;
    }
    let query = encode(&url);
    let request = Request::get(&format!(
        "https://{host}/api/v2/search?q={query}&resolve=true&limit=1"
    ))
    .header("authorization", &format!("Bearer {token}"));
    spawn_local(async move {
        let _ = request.send().await;
    });
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
