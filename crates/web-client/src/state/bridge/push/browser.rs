//! The browser APIs behind Web Push: service-worker registration, `PushManager`,
//! subscriptions and their encryption keys.
//!
//! Split from the parent module because every failure here is the browser's own
//! JavaScript refusal, while the module above owns the server's row and the scope
//! upgrade.

use base64::Engine as _;
use nodus_pages::pages::settings::push::UNSUPPORTED;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::JsValue;
use web_sys::{PushSubscription, ServiceWorkerRegistration};

/// Decodes the VAPID key from base64url into the bytes `applicationServerKey` wants.
///
/// The key arrives base64url, whose alphabet trades `+`/`/` for `-`/`_`. `atob` only knows
/// standard base64: it rejects `-` and `_` outright, so a key containing either (most of
/// them, since a 65-byte point encodes to 87 characters) would fail to decode. Translating
/// the two characters and restoring the stripped padding before decoding is what makes this
/// work.
#[must_use]
pub fn decode_base64url(input: &str) -> Option<Vec<u8>> {
    let input = input.trim().trim_end_matches('=');
    if input.is_empty() {
        return None;
    }
    let standard = input.replace('-', "+").replace('_', "/");
    let padded = match standard.len() % 4 {
        0 => standard,
        2 => format!("{standard}=="),
        3 => format!("{standard}="),
        _ => return None,
    };
    base64::engine::general_purpose::STANDARD
        .decode(padded)
        .ok()
}

fn window() -> Option<web_sys::Window> {
    web_sys::window()
}

fn has(object: &JsValue, property: &str) -> bool {
    js_sys::Reflect::has(object, &JsValue::from_str(property)).unwrap_or(false)
}

/// Whether this browser can subscribe at all: it needs both interfaces, and `serviceWorker`
/// only exists in a secure context.
#[must_use]
pub fn supported() -> bool {
    let Some(window) = window() else {
        return false;
    };
    has(window.as_ref(), "PushManager") && has(window.navigator().as_ref(), "serviceWorker")
}

pub(super) fn container() -> Result<web_sys::ServiceWorkerContainer, String> {
    let window = window().ok_or_else(|| String::from(UNSUPPORTED))?;
    if !has(window.navigator().as_ref(), "serviceWorker") {
        return Err(String::from(UNSUPPORTED));
    }
    Ok(window.navigator().service_worker())
}

pub(super) fn js_error(error: &JsValue) -> String {
    error
        .as_string()
        .or_else(|| {
            error
                .dyn_ref::<js_sys::Error>()
                .map(|error| String::from(error.message()))
        })
        .unwrap_or_else(|| String::from("the browser refused the push subscription"))
}

pub(super) async fn resolved(promise: js_sys::Promise) -> Result<JsValue, String> {
    wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .map_err(|error| js_error(&error))
}

/// The existing registration, without creating one.
pub(super) async fn registered() -> Result<Option<ServiceWorkerRegistration>, String> {
    let answer = resolved(container()?.get_registration()).await?;
    if answer.is_null() || answer.is_undefined() {
        return Ok(None);
    }
    answer
        .dyn_into::<ServiceWorkerRegistration>()
        .map(Some)
        .map_err(|_| String::from("the browser answered with something other than a registration"))
}

pub(super) fn keys(subscription: &PushSubscription) -> Result<(String, String), String> {
    let key = |name| -> Result<String, String> {
        let buffer = subscription
            .get_key(name)
            .map_err(|error| js_error(&error))?
            .ok_or_else(|| {
                String::from("the browser’s subscription is missing an encryption key")
            })?;
        Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(js_sys::Uint8Array::new(&buffer).to_vec()))
    };
    Ok((
        key(web_sys::PushEncryptionKeyName::P256dh)?,
        key(web_sys::PushEncryptionKeyName::Auth)?,
    ))
}
