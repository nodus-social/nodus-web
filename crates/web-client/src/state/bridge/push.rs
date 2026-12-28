//! The browser half of Web Push: one service worker, one `PushManager` subscription, and the
//! requests that keep the browser's subscription and the server's row naming the same
//! endpoint.
//!
//! The order in [`unsubscribe`] is the point of this module. The server row is deleted first
//! and the browser only drops its subscription once the server has answered 204. When the
//! delete fails the browser subscription is kept, so the two sides can never disagree about
//! which of them is authoritative: the server still refuses delivery to the endpoint it
//! removed, or still holds the one the browser kept.
//!
//! Nothing here runs until the reader asks: subscribing registers the worker, which is why
//! registration lives in [`subscribe`] and not at sign-in.

use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::JsValue;
use web_sys::{PushSubscription, PushSubscriptionOptionsInit, ServiceWorkerRegistration};

mod browser;
mod upgrade;

pub use nodus_pages::pages::settings::push::{UPGRADE_ACTION, UPGRADE_REQUIRED};

pub use self::browser::{decode_base64url, supported};

use self::browser::{container, js_error, keys, registered, resolved};

pub(crate) use self::upgrade::{
    clear_upgrade_attempt, mark_upgrade_attempt, record_upgrade_failure, take_upgrade_notice,
    upgrade_attempted,
};

/// Where the worker is served. The SSR host answers it with `Service-Worker-Allowed: /`.
pub const SCRIPT: &str = "/sw.js";

/// Which kinds to deliver, as the wire spells them.
///
/// Every kind starts on, matching the server's own default for a new subscription. Kinds the
/// object does not mention keep that default, so a row written by a client that only knows
/// some of the kinds still parses here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alerts {
    #[serde(default = "enabled")]
    pub mention: bool,
    #[serde(default = "enabled")]
    pub favourite: bool,
    #[serde(default = "enabled")]
    pub reblog: bool,
    #[serde(default = "enabled")]
    pub follow: bool,
}

const fn enabled() -> bool {
    true
}

impl Default for Alerts {
    fn default() -> Self {
        Self {
            mention: true,
            favourite: true,
            reblog: true,
            follow: true,
        }
    }
}

impl Alerts {
    /// The flag for one wire name. An unknown name is off, never on.
    #[must_use]
    pub fn get(&self, kind: &str) -> bool {
        match kind {
            "mention" => self.mention,
            "favourite" => self.favourite,
            "reblog" => self.reblog,
            "follow" => self.follow,
            _ => false,
        }
    }

    /// Sets one flag by wire name. An unknown name changes nothing.
    pub fn set(&mut self, kind: &str, value: bool) {
        match kind {
            "mention" => self.mention = value,
            "favourite" => self.favourite = value,
            "reblog" => self.reblog = value,
            "follow" => self.follow = value,
            _ => {}
        }
    }
}

/// What `GET /api/v1/push/subscription` answers while subscribed.
///
/// The answer also carries the row's `id` and `endpoint`, which this client reads from the
/// browser's own subscription instead: the row is the server's copy, the browser's is the one
/// that can actually be unsubscribed.
#[derive(Debug, Clone, Deserialize)]
pub struct Subscription {
    /// base64url of an uncompressed P-256 point: the VAPID public key.
    pub server_key: String,
    pub alerts: Alerts,
}

/// The body `POST` and `PUT` take: Mastodon's `subscription`/`data` nesting, not a flat object.
#[derive(Debug, Serialize)]
struct Request<'a> {
    subscription: Bound<'a>,
    data: Data,
}

#[derive(Debug, Serialize)]
struct Bound<'a> {
    endpoint: &'a str,
    keys: Keys<'a>,
}

#[derive(Debug, Serialize)]
struct Keys<'a> {
    p256dh: &'a str,
    auth: &'a str,
}

#[derive(Debug, Serialize)]
struct Data {
    alerts: Alerts,
}

/// `GET`/`POST`/`PUT`/`DELETE /api/v1/push/subscription` base.
fn push_url() -> Result<url::Url, PushError> {
    super::instance_transport()
        .ok_or_else(|| PushError::Message(String::from("No active instance connection")))?
        .url("/api/v1/push/subscription")
        .map_err(|error| PushError::Message(error.to_string()))
}

/// Why a push request failed, as the card needs to act on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushError {
    /// The token lacks the `push` scope, so the card should offer the upgrade action.
    MissingScope,
    /// Any other refusal or transport failure, already phrased for the reader.
    Message(String),
}

impl PushError {
    /// A sentence fit for the card, naming the action that resolves a scope refusal.
    #[must_use]
    pub fn sentence(&self) -> &str {
        match self {
            Self::MissingScope => SCOPE_REFUSED,
            Self::Message(message) => message,
        }
    }
}

impl From<String> for PushError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

/// The sentence shown when the stored token lacks the `push` scope. The action opens the
/// instance's own consent page and keeps the current session; the page spells the sentence
/// once so the bridge and the card cannot drift.
pub const SCOPE_REFUSED: &str = UPGRADE_REQUIRED;

/// The sentence shown when an upgrade could not start or was refused. It names what
/// happened and the action the card still offers without asking the reader to sign in again.
#[must_use]
pub fn upgrade_failure(reason: &str) -> String {
    format!(
        "Push notifications are still off: {reason}. Choose “{UPGRADE_ACTION}” to try again; \
         your current session stays active."
    )
}

thread_local! {
    static KNOWN_ABSENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Reads the server's row, or `None` when this account has no subscription.
///
/// Checks the browser's local service-worker / `PushManager` registration first so an
/// unsubscribed browser returns `Ok(None)` with zero network requests and zero 404s.
pub async fn read() -> Result<Option<Subscription>, PushError> {
    if KNOWN_ABSENT.with(std::cell::Cell::get) {
        return Ok(None);
    }
    if !supported() {
        return Ok(None);
    }
    let Some(registration) = registered().await.ok().flatten() else {
        return Ok(None);
    };
    let manager = registration.push_manager().ok();
    let has_browser_sub = match manager {
        Some(mgr) => mgr
            .get_subscription()
            .ok()
            .map(|p| async move {
                resolved(p)
                    .await
                    .ok()
                    .is_some_and(|v| !v.is_null() && !v.is_undefined())
            }),
        None => None,
    };
    if let Some(check) = has_browser_sub {
        if !check.await {
            return Ok(None);
        }
    } else {
        return Ok(None);
    }
    let transport = super::instance_transport()
        .ok_or_else(|| PushError::Message(String::from("No active instance connection")))?;
    match transport
        .fetch::<Subscription>(transport.get(push_url()?))
        .await
    {
        Ok(subscription) => {
            KNOWN_ABSENT.with(|flag| flag.set(false));
            Ok(Some(subscription))
        }
        Err(nodus_mastodon::Error::Status { status: 404, .. }) => {
            KNOWN_ABSENT.with(|flag| flag.set(true));
            Ok(None)
        }
        Err(nodus_mastodon::Error::Unauthorized) => Err(PushError::MissingScope),
        Err(error) => Err(PushError::Message(error.to_string())),
    }
}

/// The sentence a client with no push key is shown, in place of the toggle.
pub const NO_KEY: &str =
    "This instance did not publish a push key to this client, so this browser cannot subscribe.";

/// `configuration.vapid.public_key` from the instance document.
///
/// The public key belongs to the instance, not to the account, and Mastodon publishes it in
/// the instance document — which the shell fetches for every visitor, signed in or not. That
/// makes it the one source that answers before any subscription exists.
///
/// Nothing here treats absence as a failure: the document omits `configuration.vapid`
/// entirely when the instance has no key, and the app-registration answer carries
/// `vapid_key: null` in the same situation. Both mean "ask the next source".
async fn instance_key() -> Option<String> {
    let transport = super::instance_transport()?;
    let url = transport.url("/api/v2/instance").ok()?;
    let bytes = transport.fetch_bytes(transport.get(url)).await.ok()?;
    let document: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    document
        .get("configuration")?
        .get("vapid")?
        .get("public_key")?
        .as_str()
        .map(str::to_owned)
        .filter(|key| !key.trim().is_empty())
}

/// The key this browser must subscribe against, from the first source that has one.
///
/// The instance document answers first, and it is the primary path: it is public, the shell
/// already has it, and it exists before the account has any subscription. `server_key` on
/// `GET /api/v1/push/subscription` is the fallback for an account that subscribed on another
/// device, and it can only be the fallback, because that read 404s exactly when the key is
/// still needed. The app-registration answer also carries `vapid_key`, but this client does
/// not keep that response, so there is nothing to read it from.
///
/// No key from any source is a fact worth printing rather than passing a guess to
/// `pushManager.subscribe`.
pub async fn application_server_key() -> Result<Vec<u8>, PushError> {
    let encoded = match instance_key().await {
        Some(key) => key,
        None => match read().await? {
            Some(subscription) => subscription.server_key,
            None => return Err(PushError::Message(String::from(NO_KEY))),
        },
    };
    let message = "The instance sent a push key that is not base64url";
    decode_base64url(&encoded).ok_or_else(|| PushError::Message(String::from(message)))
}

/// What the card needs to know: whether a push key exists, and the server's row if there is
/// one.
///
/// The instance document is only asked when there is no row: a subscribed account names its
/// own key through `server_key`, and one fewer request on the settings tab is one fewer thing
/// the page waits on.
fn notification_permission_granted() -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let Ok(notif) = js_sys::Reflect::get(&window, &"Notification".into()) else {
        return false;
    };
    js_sys::Reflect::get(&notif, &"permission".into())
        .ok()
        .and_then(|v| v.as_string())
        .is_some_and(|p| p == "granted")
}

pub async fn state() -> Result<State, PushError> {
    // Only query `/api/v1/push/subscription` when this browser has actually granted
    // Notification permission; otherwise a subscription cannot exist here and asking
    // would only produce a 404 in DevTools.
    let subscription = if notification_permission_granted() {
        read().await?
    } else {
        None
    };
    let keyed = subscription.is_some() || instance_key().await.is_some();
    Ok(State {
        keyed,
        subscription,
    })
}

/// Whether this client can subscribe at all, and the row the server holds if it has one.
pub struct State {
    /// Whether the instance gave this client a push key, from either source.
    pub keyed: bool,
    /// The server's subscription row, when the account has one.
    pub subscription: Option<Subscription>,
}

/// Registers the worker, subscribes, and records the subscription on the server.
///
/// The key is resolved first: a subscription built against the wrong key is useless, and the
/// sentence saying this client has no key belongs here rather than after the browser has
/// already been handed a subscription nobody can deliver to.
pub async fn subscribe(alerts: Alerts) -> Result<(), PushError> {
    KNOWN_ABSENT.with(|flag| flag.set(false));
    let transport = super::instance_transport()
        .ok_or_else(|| PushError::Message(String::from("No active instance connection")))?;
    let key = application_server_key().await?;

    let registration = resolved(container()?.register(SCRIPT))
        .await?
        .dyn_into::<ServiceWorkerRegistration>()
        .map_err(|_| {
            String::from("the browser answered with something other than a registration")
        })?;
    let manager = registration
        .push_manager()
        .map_err(|error| js_error(&error))?;

    let options = PushSubscriptionOptionsInit::new();
    options.set_user_visible_only(true);
    let key: JsValue = js_sys::Uint8Array::from(key.as_slice()).into();
    options.set_application_server_key(&key);

    let subscription = resolved(
        manager
            .subscribe_with_options(&options)
            .map_err(|error| js_error(&error))?,
    )
    .await?
    .dyn_into::<PushSubscription>()
    .map_err(|_| String::from("the browser answered with something other than a subscription"))?;
    let (p256dh, auth) = keys(&subscription)?;
    let body = Request {
        subscription: Bound {
            endpoint: &subscription.endpoint(),
            keys: Keys {
                p256dh: &p256dh,
                auth: &auth,
            },
        },
        data: Data { alerts },
    };
    let body = serde_json::to_vec(&body).map_err(|error| PushError::Message(error.to_string()))?;
    let answer = transport
        .send_empty(transport.post_body(push_url()?, "application/json", body))
        .await;
    if let Err(error) = answer {
        // The server refused the row the browser now holds: undo it, so the reader can retry
        // from a state both sides agree on.
        let _ = subscription.unsubscribe();
        return Err(refusal(&error));
    }
    Ok(())
}

/// Records new alert flags. Only `data.alerts` is sent: the server keeps every kind it was
/// not told about.
pub async fn update(alerts: Alerts) -> Result<(), PushError> {
    let transport = super::instance_transport()
        .ok_or_else(|| PushError::Message(String::from("No active instance connection")))?;
    let body = serde_json::json!({ "data": { "alerts": alerts } });
    let body = serde_json::to_vec(&body).map_err(|error| PushError::Message(error.to_string()))?;
    transport
        .send_empty(transport.put_body(push_url()?, body))
        .await
        .map_err(|error| refusal(&error))
}

/// Deletes the server's row first, and only then drops the browser's subscription.
///
/// A failed delete stops here and leaves the browser subscribed. Unsubscribing first would
/// leave a row the server still pushes to with no browser behind it, and no way for this
/// device to name the endpoint that should go.
pub async fn unsubscribe() -> Result<(), PushError> {
    let transport = super::instance_transport()
        .ok_or_else(|| PushError::Message(String::from("No active instance connection")))?;
    let Some(registration) = registered().await? else {
        return Ok(());
    };
    let Ok(manager) = registration.push_manager() else {
        return Ok(());
    };
    let promise = manager
        .get_subscription()
        .map_err(|error| js_error(&error))?;
    let held = resolved(promise).await?;
    if held.is_null() || held.is_undefined() {
        return Ok(());
    }
    let subscription = held.dyn_into::<PushSubscription>().map_err(|_| {
        String::from("the browser answered with something other than a subscription")
    })?;

    // A DELETE with a body: the server removes the row it is told about, so the endpoint
    // travels as the same `subscription[endpoint]` field the other verbs take.
    transport
        .send_empty(transport.delete_form(
            push_url()?,
            &[("subscription[endpoint]", subscription.endpoint())],
        ))
        .await
        .map_err(|error| refusal(&error))?;

    let promise = subscription
        .unsubscribe()
        .map_err(|error| js_error(&error))?;
    resolved(promise).await?;
    Ok(())
}

/// The server's own sentence when it refused, since these refusals are printed as written
/// (a 501 names the variable an operator must set). A `403` carries no such sentence, so
/// it maps to the upgrade action instead.
fn refusal(error: &nodus_mastodon::Error) -> PushError {
    match error {
        nodus_mastodon::Error::Status { message, .. } if !message.trim().is_empty() => {
            PushError::Message(message.clone())
        }
        nodus_mastodon::Error::Unauthorized => PushError::MissingScope,
        other => PushError::Message(other.to_string()),
    }
}

#[cfg(test)]
mod tests;
