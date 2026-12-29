//! The browser-local session record and the verbs that change the session.
//!
//! The SDK keeps the live session; this module keeps the *remembered* one, so a
//! reload does not make the user paste a token again. `record` owns the storage
//! format; this file owns the verbs, and `state::bridge` re-exports them so call
//! sites keep saying `bridge::sign_in` and friends.

use leptos::prelude::*;
use nodus_client_core::model::Account;
use nodus_client_sdk::instance_api::{Instance, InstanceApi};
use nodus_client_sdk::protocol::Protocol;
use nodus_client_sdk::state::Session;
use nodus_protocol::{BrowserInstance, GlooTransport};
use nodus_web::shared::account_state::Announcement;
use wasm_bindgen::JsCast as _;

use self::record::StoredSession;
use super::capabilities;
use super::feed::load_first_page;
use super::misskey::MisskeyBridge;
use super::{WebSdk, WebSdkError, feed_ui, forget_account_views, handle, install, provider};

mod record;
/// What the signed-in account's own credentials document says about its staff role.
pub(super) mod staff;
mod upgrade;

pub use self::upgrade::sign_in_same_account;

/// Re-establishes a stored session without blocking the first paint.
///
/// Called by [`super::init`] once the unauthenticated SDK exists. A host we can no
/// longer parse (or a hand-edited record) is not a session: it is dropped rather
/// than failing every boot.
pub(super) fn restore_saved() {
    let Some(stored) = record::load() else {
        return;
    };
    let Ok(instance) = Instance::parse(&stored.host) else {
        super::forget_extensions();
        clear_session();
        return;
    };
    if install(&instance, &stored.token).is_err() {
        return;
    }
    adopt(&stored);
    // The SSR host can only paint a page for a browser whose cookie it already holds, and
    // a session created before this call existed (or on another device) has none. Telling
    // it here is idempotent: the server verifies the token and, if it already knows this
    // pair, keeps the same session. Without this, every reload of `/home` paints the
    // signed-out landing page and the reader waits for the client to fetch the timeline.
    announce_to_server(&stored.host, &stored.token);
    restore(stored, instance);
}

/// Shows the remembered session before the instance has confirmed it.
///
/// Without this the app renders the sign-in screen from first paint until
/// `verify_credentials` answers, which is the flash the user sees on every reload.
/// The record is the browser's own memory of a session the instance granted; the
/// token is what the instance actually checks, so adopting it can only ever be
/// cosmetic between one request and the next.
fn adopt(stored: &StoredSession) {
    // The host is what makes a bare `/status/{id}` readable next time, so write it before
    // anything can fail.
    record::remember_host(&stored.host);
    if stored.account_id.is_empty() {
        return;
    }
    let Some(sdk) = handle() else {
        return;
    };
    sdk.adopt_session(Session {
        host: stored.host.clone(),
        account_id: stored.account_id.clone(),
        acct: stored.acct.clone(),
        scopes: scopes(),
    });
    super::style::on_account_activated(&stored.host, &stored.account_id);
}

/// Asks the instance which account `token` belongs to, in the dialect it speaks.
///
/// The probe runs on a throwaway transport, so a token the instance refuses never reaches
/// the session already on screen. `protocol` is passed in because the caller needs it again
/// after the answer: `sdk.sign_in` proves the token a second time, through the SDK.
async fn probe_account(
    instance: &Instance,
    token: &str,
    protocol: Protocol,
) -> Result<Account, String> {
    let rejected = |error: String| format!("The instance rejected this token: {error}");
    match protocol {
        Protocol::Misskey => {
            let bridge = MisskeyBridge::with_transport(instance, token, GlooTransport::new());
            bridge
                .verify_credentials()
                .await
                .map_err(|error| rejected(error.to_string()))
        }
        Protocol::Nodus | Protocol::Mastodon => BrowserInstance::new(instance, token)
            .verify_credentials()
            .await
            .map_err(|error| rejected(error.to_string())),
    }
}

/// Signs in with a pasted token and loads the first page of the feed.
///
/// The token is verified against the instance on a throwaway transport *before*
/// anything is persisted or installed, so a rejected token cannot replace the SDK
/// the rest of the app is rendering from. Only a token the instance accepted is
/// stored (see [`save_session`]) and only then does the SDK see a session.
///
/// # Errors
///
/// Returns a message fit for an inline error: bad input, an unparseable host, a
/// rejected token, or a failed bridge install. Nothing is saved on error.
pub async fn sign_in(host: &str, token: &str) -> Result<(), String> {
    let host = host.trim();
    let token = token.trim();
    if host.is_empty() || token.is_empty() {
        return Err("An instance host and an access token are both required.".to_owned());
    }

    // One canonical address for the probe, the SDK record and the admin grant; storing
    // the raw input is what made a `https://`-prefixed sign-in invisible to
    // `admin_transport`.
    let endpoint = crate::state::oauth::normalise_host(host)?;
    let instance = Instance::parse(&endpoint.url("")).map_err(|error| error.to_string())?;

    // Which API the server serves decides which client can even check the token: a Misskey
    // instance has no `accounts/verify_credentials`, so probing it with the Mastodon client
    // would reject a token the instance would have accepted. The probe is the same one the
    // session installs, started once here and awaited.
    provider::watch(&instance);
    let protocol = provider::ensure().await;
    let account = probe_account(&instance, token, protocol).await?;

    // The token is the instance's to accept, and only then does the account on screen
    // change: a rejected token leaves the session that is already here alone. Installing
    // the new session can fail too, and a failed install leaves the current one on screen.
    install(&instance, token)?;
    // Whatever was read for the session this sign-in replaces — the rail's cards, the
    // notifications, the extension answer, a staff role — describes the account that left,
    // and the document itself is not rebuilt to say so.
    forget_account_views();

    let Some(sdk) = handle() else {
        return Err("The SDK is not running.".to_owned());
    };
    let ui = feed_ui();
    ui.error.set(None);
    let session = match protocol {
        Protocol::Misskey => {
            // The SDK's own sign-in verifies through its Mastodon client, which a Misskey
            // server cannot answer; the token was just proved against the API this server
            // does serve, so the session is adopted rather than re-verified.
            let session = Session {
                host: endpoint.host.clone(),
                account_id: account.id,
                acct: account.acct,
                scopes: scopes(),
            };
            sdk.adopt_session(session.clone());
            session
        }
        Protocol::Nodus | Protocol::Mastodon => sdk
            .sign_in(&endpoint.host, scopes())
            .await
            .map_err(|error| error.to_string())?,
    };
    // After `sign_in`, because the account handle it returns is what a restored
    // session needs to display before its first request.
    save_session(&endpoint.host, token, &session);
    // The document's island answered for the host that was on screen before this sign-in,
    // so the account arriving has to hear its own instance's answer.
    capabilities::settle_session(&sdk);
    // Tell the SSR host, so its documents can be painted for this account. Failure is
    // not an error the reader needs: the client works without a server session.
    announce_to_server(&endpoint.host, token);
    super::style::on_account_activated(&endpoint.host, &session.account_id);

    ui.refreshing.set(true);
    load_first_page(&sdk, ui).await;
    Ok(())
}

/// Signs out: forgets the stored session and tells the SDK.
pub fn sign_out() {
    let Some(sdk) = handle() else {
        let stored = record::load();
        forget_on_server();
        clear_session();
        if let Some(stored) = stored {
            wasm_bindgen_futures::spawn_local(async move {
                crate::state::oauth::revoke_token(&stored.host, &stored.token).await;
                crate::state::oauth::end_auth_session(&stored.host, None).await;
            });
        }
        return;
    };
    // Clear the active account's session record and admin grant before `forget` switches
    // to any fallback account, otherwise `clear_session` would wipe the fallback's record.
    let revoke_target = super::session_host().zip(super::session_token());
    let admin_tok = super::current_admin_token();
    let account_id = super::current_account_id();
    let protocol = provider::protocol().get_untracked();
    super::forget_extensions();
    clear_session();
    // The account being signed out is the one on screen, and it is the only one this
    // gesture may forget: the others keep their tokens and their SDKs.
    if let Some(key) = super::active_key() {
        super::forget(&key);
    }
    let other_on_same_host = revoke_target.as_ref().is_some_and(|(host, _)| {
        super::accounts::load()
            .iter()
            .any(|account| account.host.eq_ignore_ascii_case(host))
    });
    if let Some((host, token)) = revoke_target {
        wasm_bindgen_futures::spawn_local(async move {
            if protocol == Protocol::Misskey {
                crate::state::oauth::revoke_misskey_token(&host, &token).await;
            } else {
                crate::state::oauth::revoke_token(&host, &token).await;
            }
            if let Some(admin_token) = admin_tok {
                crate::state::oauth::revoke_token(&host, &admin_token).await;
            }
            if protocol != Protocol::Misskey {
                let scoped = if other_on_same_host {
                    account_id.as_deref()
                } else {
                    None
                };
                crate::state::oauth::end_auth_session(&host, scoped).await;
            }
        });
    }
    if super::active_key().is_none() {
        forget_on_server();
    }
    if let Some(window) = web_sys::window() {
        if let Ok(Some(storage)) = window.session_storage() {
            let _ = storage.remove_item(SSR_RELOADED);
        }
    }
    wasm_bindgen_futures::spawn_local(async move {
        // `sign_out` dispatches `SignedOut` before awaiting the cache clear, so the
        // UI flips on the next microtask; a cache failure has nothing left to show.
        let _ = sdk.sign_out().await;
    });
}

/// Turns server-side sync on or off, with telemetry as a separate consent.
///
/// # Errors
///
/// Returns a message fit for inline display (typically not signed in, or the API
/// refused the request).
pub async fn set_sync(enable: bool, telemetry_opt_in: bool) -> Result<(), String> {
    let sdk = handle().ok_or_else(|| "Not signed in.".to_owned())?;
    sdk.set_sync(enable, telemetry_opt_in)
        .await
        .map_err(|error| error.to_string())
}

/// Asks the server what it holds for this account (sync consent, telemetry).
///
/// Settings calls this on open so the toggle describes the server: another browser
/// may have turned sync off, and a toggle that only remembers this tab would lie.
pub async fn load_sync_consent() -> Result<(), String> {
    let sdk = handle().ok_or_else(|| "Not signed in.".to_owned())?;
    sdk.load_sync_consent()
        .await
        .map(drop)
        .map_err(|error| error.to_string())
}

/// Remembers the session for the next page load.
///
/// # Milestone-1 caveat
///
/// The token lives in `localStorage` in plain text. That is a deliberate
/// milestone-1 trade-off so a reload does not make the user paste a token again;
/// the PKCE + `IndexedDB` design in `web/docs/03-data-layer.md` replaces it —
/// there the browser holds a revocable OAuth token and the secret never reaches a
/// JS-readable string. Until then this is the only place that touches storage, and
/// the sign-in view goes through it rather than calling `localStorage` itself.
///
/// A storage failure (full, disabled, private mode) is not fatal: the session
/// works for this page load and the next one asks for the token again.
pub fn save_session(host: &str, token: &str, session: &Session) {
    record::store(host, token, &session.account_id, &session.acct);
    record::remember_host(host);
    // Preserve any cached avatar URL when updating an existing account entry.
    let key = super::accounts::key(host, &session.account_id);
    let existing_avatar = super::accounts::load()
        .into_iter()
        .find(|held| held.key() == key)
        .and_then(|held| held.avatar);
    super::register(super::accounts::Account {
        host: host.to_owned(),
        token: token.to_owned(),
        id: session.account_id.clone(),
        acct: session.acct.clone(),
        avatar: existing_avatar,
    });
}

/// Persists a switched-to account as the active browser session and updates the SSR cookie.
pub(super) fn activate(host: &str, token: &str, account_id: &str, acct: &str) {
    record::store(host, token, account_id, acct);
    record::remember_host(host);
    announce_to_server(host, token);
}

/// The instance this browser last read from.
///
/// Used by the anonymous post view: a shared `/status/{id}` link has no host, and the
/// only defensible guess is the instance the reader already used.
pub fn remembered_host() -> Option<String> {
    // A live session knows its host; the record is a fallback for a reader who has never
    // signed in here (or has since signed out).
    if let Some(host) =
        handle().and_then(|sdk| sdk.state().session.get().map(|session| session.host))
    {
        return Some(host);
    }
    record::remembered_host()
}

/// Starts a *separate* authorization for background sync (D37).
///
/// The service registers its own application and asks the user to approve it, so the
/// token it stores is scoped to what it does (`read`) instead of being a copy of this
/// browser's token. Returns the instance URL to send the user to.
///
/// # Errors
///
/// A message fit for inline display: not signed in, the request failed, or the service
/// answered something that is not a URL.
pub async fn authorize_sync() -> Result<String, String> {
    let Some(stored) = record::load() else {
        return Err("Sign in on this browser first.".to_owned());
    };
    let base = super::api_base().ok_or_else(|| "No API base URL.".to_owned())?;
    let response = gloo_net::http::Request::post(
        base.join("api/v1/sync/authorize")
            .map_err(|error| error.to_string())?
            .as_str(),
    )
    .header("authorization", &format!("Bearer {}", stored.token))
    .header("x-instance-host", &stored.host)
    .header("x-contract-version", nodus_shared::CONTRACT_VERSION)
    .send()
    .await
    .map_err(|error| format!("Could not reach the service: {error}"))?;
    if !response.ok() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("The service answered {status}: {body}"));
    }
    // The browser's own parser, as everywhere else in this crate: one field is not
    // worth a deserializer in the bundle.
    let body = response
        .text()
        .await
        .map_err(|error| format!("The answer could not be read: {error}"))?;
    let parsed = js_sys::JSON::parse(&body)
        .map_err(|_| "The service did not answer with JSON.".to_owned())?;
    js_sys::Reflect::get(&parsed, &wasm_bindgen::JsValue::from_str("url"))
        .ok()
        .and_then(|url| url.as_string())
        .ok_or_else(|| "The service did not answer with an authorize URL.".to_owned())
}

/// Forgets the stored session. Does not touch the SDK; see [`sign_out`] for that.
pub fn clear_session() {
    // The admin grant moderates, so it must not outlive the session the operator
    // believes they closed. `forget_admin_token` reads the host from the SDK, which is
    // still the old session at this point, so it is called before anything is reset.
    super::forget_admin_token();
    // A sign-out also deletes the host's cookie, so the pair recorded here is stale: the
    // next sign-in must announce even when it resumes the same token.
    ANNOUNCEMENT.with_borrow_mut(|slot| *slot = None);
    record::clear();
    super::forget_feed_id();
    // An impression names a user who is signing out; the count would be against
    // nobody, and the next session must not inherit the previous list's queue.
    super::impressions::forget();
}

/// Asks the instance who the stored token belongs to, in the dialect it speaks.
///
/// The SDK's own `sign_in` proves the token through its Mastodon client, which a Misskey
/// server cannot answer; a Misskey session is proven through `/api/i` and then adopted,
/// exactly as [`sign_in`] does it.
async fn confirm_session(
    sdk: &WebSdk,
    instance: &Instance,
    host: &str,
    token: &str,
    protocol: Protocol,
) -> Result<Session, WebSdkError> {
    match protocol {
        Protocol::Misskey => {
            let bridge = MisskeyBridge::with_transport(instance, token, GlooTransport::new());
            let account = bridge
                .verify_credentials()
                .await
                .map_err(WebSdkError::Instance)?;
            let session = Session {
                host: host.to_owned(),
                account_id: account.id,
                acct: account.acct,
                scopes: scopes(),
            };
            sdk.adopt_session(session.clone());
            Ok(session)
        }
        Protocol::Nodus | Protocol::Mastodon => sdk.sign_in(host, scopes()).await,
    }
}

/// Re-establishes a stored session without blocking the first paint.
///
/// The SDK's `Session` carries the account id, which a local record would be
/// lying about if the account changed, so the restore asks the instance who the
/// token belongs to and then loads the feed.
fn restore(stored: StoredSession, instance: Instance) {
    let Some(sdk) = handle() else {
        return;
    };
    let ui = feed_ui();
    ui.refreshing.set(true);
    wasm_bindgen_futures::spawn_local(async move {
        // A host that never answers must not hold the whole app on a placeholder: the
        // account stays signed in and the screen says which instance is at fault. The
        // dialect is awaited first because a Misskey server answers no Mastodon
        // `verify_credentials`, so the token has to be proven through the API it serves.
        let asking = async {
            let protocol = provider::ensure().await;
            confirm_session(&sdk, &instance, &stored.host, &stored.token, protocol).await
        };
        let answered = super::patience(asking, RESTORE_PATIENCE).await;
        match answered.unwrap_or_else(|| {
            Err(WebSdkError::Instance(
                nodus_client_sdk::instance_api::Error::Transport(format!(
                    "{} did not answer in time",
                    stored.host
                )),
            ))
        }) {
            Ok(session) => {
                if super::is_current_sdk(&sdk) {
                    // Always save/register so PENDING moves into LIVE even when
                    // `account_id` and `acct` match the stored record.
                    save_session(&stored.host, &stored.token, &session);
                    super::style::on_account_activated(&stored.host, &session.account_id);
                    load_first_page(&sdk, ui).await;
                } else {
                    let bg_key = super::accounts::key(&stored.host, &session.account_id);
                    let existing_avatar = super::accounts::load()
                        .into_iter()
                        .find(|held| held.key() == bg_key)
                        .and_then(|held| held.avatar);
                    super::register_background(
                        super::accounts::Account {
                            host: stored.host.clone(),
                            token: stored.token.clone(),
                            id: session.account_id,
                            acct: session.acct,
                            avatar: existing_avatar,
                        },
                        &sdk,
                    );
                }
            }
            Err(error) => {
                if !super::is_current_sdk(&sdk) {
                    return;
                }
                // A token the instance rejected is dead: forget it so the next boot
                // does not replay it. Anything else (offline, server down) keeps it,
                // because the user's consent has not changed.
                if matches!(
                    error,
                    WebSdkError::Instance(nodus_client_sdk::instance_api::Error::Unauthorized)
                ) {
                    clear_session();
                }
                ui.error.set(Some(format!(
                    "{} could not confirm the saved session ({error}). Sign in again, or \
                     switch to another account in Settings.",
                    stored.host
                )));
                ui.refreshing.set(false);
            }
        }
    });
}

/// How long a stored session waits for its instance to confirm it.
const RESTORE_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

/// The scopes a pasted token is assumed to carry.
///
/// The instance's token page hands out the standard `read write follow push`; OAuth
/// lets the user narrow this, and PKCE requests exactly what the app uses.
pub(super) fn scopes() -> Vec<String> {
    vec![
        "read".to_owned(),
        "write".to_owned(),
        "follow".to_owned(),
        "push".to_owned(),
    ]
}

/// The `sessionStorage` key that keeps the one reload from becoming a loop.
const SSR_RELOADED: &str = "nodus-ssr-announced";

thread_local! {
    /// The one `POST /api/session` this tab has started, keyed by the pair it announces.
    /// Sign-in, restore and account switch all call [`announce_to_server`]; reusing the
    /// entry is what keeps a style sync from sending a second announcement.
    static ANNOUNCEMENT: std::cell::RefCell<Option<(String, String, Announcement)>> =
        const { std::cell::RefCell::new(None) };
}

/// The announcement for `host`/`token`, starting it on first use.
fn announcement(host: &str, token: &str) -> Announcement {
    ANNOUNCEMENT.with_borrow_mut(|slot| {
        if let Some((known_host, known_token, announcement)) = slot.as_ref()
            && known_host == host
            && known_token == token
        {
            return announcement.clone();
        }
        let announcement = Announcement::default();
        *slot = Some((host.to_owned(), token.to_owned(), announcement.clone()));
        let (host, token) = (host.to_owned(), token.to_owned());
        let answering = announcement.clone();
        wasm_bindgen_futures::spawn_local(async move {
            answering.resolve(ensure_announced(&host, &token).await);
        });
        announcement
    })
}

/// Waits for the announcement that installs this browser's cookie.
///
/// The style sync awaits this before its first `POST /api/session/style`: the route
/// answers 401 only while that cookie is absent, so joining the sign-in's own request
/// (rather than racing it) is what makes the retry a backstop instead of the normal path.
pub(crate) async fn await_announcement(host: &str, token: &str) -> bool {
    announcement(host, token).wait().await
}

/// Hands the session to the SSR host, which keeps it behind an opaque cookie.
///
/// The request is same-origin (`/api/session`), so the cookie it sets is `HttpOnly` and
/// invisible to this code — the point. If the deployment has no SSR host, the request
/// 404s and nothing changes.
fn announce_to_server(host: &str, token: &str) {
    let announcement = announcement(host, token);
    wasm_bindgen_futures::spawn_local(async move {
        let Some(window) = web_sys::window() else {
            return;
        };
        if !announcement.wait().await {
            return;
        }
        // Only reload when the client has not already adopted a session; otherwise
        // reloading mid-flight duplicates boot-time timeline fetches and races hydration.
        let has_session = handle().is_some_and(|sdk| sdk.state().session.get().is_some());
        let Some(storage) = window.session_storage().ok().flatten() else {
            return;
        };
        let already_reloaded = storage.get_item(SSR_RELOADED).ok().flatten().is_some();
        if !nodus_web::shared::account_state::announce_should_reload(has_session, already_reloaded)
        {
            return;
        }
        let _ = storage.set_item(SSR_RELOADED, "1");
        let _ = window.location().reload();
    });
}

/// Hands the session to the SSR host, and says whether the host accepted it.
///
/// [`announce_to_server`] is the boot-time verb: it spawns and may reload the page.
/// This is the same request without either, for a caller that has to run another
/// request after it — the style sync uses it to recover from a 401 that raced the
/// sign-in's own announcement.
pub(crate) async fn ensure_announced(host: &str, token: &str) -> bool {
    let body = serde_json::json!({ "host": host, "token": token }).to_string();
    let Some(window) = web_sys::window() else {
        return false;
    };
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    init.set_body(&wasm_bindgen::JsValue::from_str(&body));
    let Ok(request) = web_sys::Request::new_with_str_and_init("/api/session", &init) else {
        return false;
    };
    let _ = request.headers().set("content-type", "application/json");
    let Ok(response) =
        wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request)).await
    else {
        return false;
    };
    response
        .dyn_into::<web_sys::Response>()
        .is_ok_and(|response| response.ok())
}

/// Tells the SSR host to forget this browser's session.
fn forget_on_server() {
    wasm_bindgen_futures::spawn_local(async move {
        let Some(window) = web_sys::window() else {
            return;
        };
        let init = web_sys::RequestInit::new();
        init.set_method("DELETE");
        init.set_credentials(web_sys::RequestCredentials::SameOrigin);
        let Ok(request) = web_sys::Request::new_with_str_and_init("/api/session", &init) else {
            return;
        };
        if let Ok(response) =
            wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request)).await
        {
            let _ = response;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_assumed_session_scopes_match_the_oauth_request() {
        let assumed = scopes().join(" ");
        assert_eq!(assumed, crate::state::oauth::SCOPES);
        assert!(assumed.split(' ').any(|scope| scope == "push"));
    }
}
