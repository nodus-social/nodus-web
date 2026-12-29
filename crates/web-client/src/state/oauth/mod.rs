//! Mastodon sign-in: OAuth 2.0 authorization-code flow with PKCE.
//!
//! The flow, in order — the same one Elk and Phanpy use:
//!
//! 1. register this client with the instance (`POST /api/v1/apps`). It is a public
//!    client, so the `client_secret` in the response is never read, stored or sent;
//! 2. send the browser to `/oauth/authorize` with an S256 challenge and a `state`;
//! 3. the instance redirects back to `/oauth/callback`, where [`finish`] checks
//!    `state` and exchanges the code for a token with the verifier.
//!
//! Two properties are deliberate:
//!
//! * **No secret anywhere.** PKCE replaces the client secret, and the verifier never
//!   leaves this browser, so a leaked `client_id` buys an attacker nothing.
//! * **The pending record lives in `sessionStorage`.** It is per-tab and dies with
//!   the tab, which is exactly the lifetime of a half-finished authorization; the
//!   resulting token goes to `localStorage` through `bridge::save_session`, as before.

use url::Url;

mod api;
mod host;
mod pending;
mod pkce;

pub use pending::Purpose;

pub(crate) use host::{Endpoint, normalise_host};

/// The scopes this client actually uses; must stay in step with the scopes the
/// bridge assumes when it restores a session (`state/bridge/session/mod.rs`).
///
/// Mastodon accepts this space-separated form in the registration, the authorization
/// request and the token exchange. `push` is what `GET /api/v1/push/subscription`
/// requires; without it the browser-push card answers 403.
pub(super) const SCOPES: &str = "read write follow push";

/// The scopes the moderation screens need, requested only when the operator asks.
///
/// An admin grant never calls the push routes; those belong to the session token. Both the
/// registration and the token must carry these, and Mastodon refuses an
/// authorization request that asks for more than the app was registered with — which
/// is why the upgrade registers a second app rather than widening the first.
#[cfg_attr(
    not(feature = "admin"),
    allow(
        dead_code,
        reason = "the moderation screens are compiled out of this build"
    )
)]
pub(super) const ADMIN_SCOPES: &str = "read write follow admin:read admin:write";

/// The scopes requested for an OAuth [`pending::Purpose`].
///
/// Keeping this mapping in one place ensures app registration, the authorization
/// redirect, and the code-to-token exchange always agree on the scopes.
pub(super) const fn scopes_for(purpose: pending::Purpose) -> &'static str {
    match purpose {
        pending::Purpose::SignIn | pending::Purpose::PushUpgrade => SCOPES,
        pending::Purpose::Admin => ADMIN_SCOPES,
    }
}

/// Where the instance sends the browser back.
///
/// The same string is registered as `redirect_uris` and echoed to `/oauth/token`:
/// Mastodon requires all three to match exactly, so it is defined once, in
/// `shared::router`, where the route table that parses the address bar can reach it too.
pub(crate) const CALLBACK_PATH: &str = crate::shared::router::CALLBACK_PATH;

/// Whether `path` is an in-app absolute path a callback may navigate to: a single slash,
/// not a protocol-relative address that leaves the origin.
#[must_use]
pub(crate) fn safe_return_to(path: &str) -> bool {
    path.starts_with('/') && !path.starts_with("//")
}

/// Starts the flow: register the client, stash the pending record, leave the page.
///
/// On success the browser is navigating to the instance, so the caller mostly sees
/// the error branch; `Ok(())` is returned right after `location.assign`.
///
/// # Errors
///
/// A message fit for an inline alert: bad host input, no usable page origin, the
/// instance refusing app registration, Web Crypto unavailable, or `sessionStorage`
/// blocked. Nothing is stored and no navigation happens when this returns `Err`.
pub async fn begin(host: &str) -> Result<(), String> {
    begin_with(host, pending::Purpose::SignIn, "", "", None, None).await
}

/// Starts a sign-in flow that prompts for a different account on `host` without clearing
/// the existing browser auth session.
pub async fn begin_add_account(host: &str) -> Result<(), String> {
    begin_with(host, pending::Purpose::SignIn, "", "", Some("login"), None).await
}

/// Starts the admin grant: same flow, wider scopes, different purpose.
///
/// Nothing about the session changes if the operator refuses; the callback simply has
/// no token to store.
#[cfg_attr(
    not(feature = "admin"),
    allow(
        dead_code,
        reason = "the moderation screens are compiled out of this build"
    )
)]
pub async fn begin_admin(host: &str, account_id: &str, return_to: &str) -> Result<(), String> {
    let hint = active_login_hint();
    begin_with(
        host,
        pending::Purpose::Admin,
        account_id,
        return_to,
        None,
        hint.as_deref(),
    )
    .await
}

/// Starts an upgrade that adds the standard scopes, including `push`, to the account already
/// signed in, and returns the browser to `return_to` afterwards.
///
/// Nothing about the current session changes until the callback proves a new token;
/// refusing the instance's consent page leaves it untouched.
///
/// # Errors
///
/// Same as [`begin`]: bad host input, no usable page origin, the instance refusing app
/// registration, Web Crypto unavailable, or `sessionStorage` blocked.
pub async fn begin_push_upgrade(host: &str, return_to: &str) -> Result<(), String> {
    let hint = active_login_hint();
    begin_with(
        host,
        pending::Purpose::PushUpgrade,
        "",
        return_to,
        None,
        hint.as_deref(),
    )
    .await
}

/// Best-effort revocation of an OAuth bearer token on `host`.
///
/// This revokes only the bearer token and does not clear the browser's `nodus_auth`
/// session cookie; callers ending the browser session should separately call
/// [`end_auth_session`].
pub async fn revoke_token(host: &str, token: &str) {
    if token.trim().is_empty() {
        return;
    }
    let Ok(endpoint) = normalise_host(host) else {
        return;
    };
    let url = endpoint.url("/oauth/revoke");
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("token", token)
        .finish();
    if let Ok(request) = gloo_net::http::Request::post(&url)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
    {
        let _ = request.send().await;
    }
}

/// Best-effort revocation of a Misskey access token on `host`.
pub async fn revoke_misskey_token(host: &str, token: &str) {
    if token.trim().is_empty() {
        return;
    }
    let Ok(endpoint) = normalise_host(host) else {
        return;
    };
    let url = endpoint.url("/api/i/revoke-token");
    let body = serde_json::json!({ "i": token, "token": token }).to_string();
    if let Ok(request) = gloo_net::http::Request::post(&url)
        .header("content-type", "application/json")
        .body(body)
    {
        let _ = request.send().await;
    }
}

/// Ends the same-origin browser auth session (`POST /auth/logout`).
///
/// When `account_id` is `Some(id)`, the logout is scoped to that account so other
/// signed-in accounts on the same host keep their browser auth session. Only sent when
/// `host` matches the current page origin; errors are ignored.
pub async fn end_auth_session(host: &str, account_id: Option<&str>) {
    let Ok(endpoint) = normalise_host(host) else {
        return;
    };
    let Some(window) = web_sys::window() else {
        return;
    };
    let Ok(page_host) = window.location().host() else {
        return;
    };
    if !endpoint.host.eq_ignore_ascii_case(&page_host) {
        return;
    }
    let body = match account_id {
        Some(id) => url::form_urlencoded::Serializer::new(String::new())
            .append_pair("account_id", id)
            .finish(),
        None => String::new(),
    };
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    init.set_body(&wasm_bindgen::JsValue::from_str(&body));
    let Ok(request) = web_sys::Request::new_with_str_and_init("/auth/logout", &init) else {
        return;
    };
    let headers = request.headers();
    let _ = headers.set("accept", "application/json");
    let _ = headers.set("content-type", "application/x-www-form-urlencoded");
    let _ = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request)).await;
}

fn active_login_hint() -> Option<String> {
    crate::state::bridge::with_sdk(|sdk| {
        sdk.state().session.get().and_then(|session| {
            let local = session
                .acct
                .trim()
                .trim_start_matches('@')
                .split('@')
                .next()
                .unwrap_or_default();
            (!local.is_empty()).then(|| local.to_owned())
        })
    })
}

/// The shared body of all three flows.
async fn begin_with(
    host: &str,
    purpose: pending::Purpose,
    account_id: &str,
    return_to: &str,
    prompt: Option<&str>,
    login_hint: Option<&str>,
) -> Result<(), String> {
    let scopes = scopes_for(purpose);
    let endpoint = normalise_host(host)?;
    let origin = origin()?;
    let redirect_uri = format!("{origin}{CALLBACK_PATH}");
    let app = api::register_app(&endpoint, &origin, &redirect_uri, scopes).await?;

    let verifier = pkce::verifier()?;
    let challenge = pkce::challenge(&verifier).await?;
    let state = pkce::state()?;

    // Persist before redirecting: if this fails the flow cannot be completed, and the
    // user should hear it here rather than after a round trip to the instance.
    pending::save(&pending::Pending {
        host: endpoint.host.clone(),
        client_id: app.client_id.clone(),
        client_secret: app.client_secret.clone(),
        verifier,
        state: state.clone(),
        redirect_uri: redirect_uri.clone(),
        purpose,
        account_id: account_id.to_owned(),
        return_to: return_to.to_owned(),
    })?;

    let url = authorize_url(
        &endpoint,
        &app.client_id,
        &redirect_uri,
        &challenge,
        &state,
        scopes,
        prompt,
        login_hint,
    )?;
    window()?
        .location()
        .assign(&url)
        .map_err(|_| "Could not open the instance’s authorization page.".to_owned())
}

/// Completes the flow from the callback's query string.
///
/// The caller hands the token to [`crate::state::bridge::sign_in`], which verifies it
/// against the instance before anything is installed or saved.
///
/// # Errors
///
/// A [`Failure`] carrying the message fit for an inline alert: the instance refused
/// (`error=access_denied`), the callback is missing its code, there is no pending record in
/// this tab, `state` does not match, or the token exchange was rejected. The pending record
/// is cleared in every case, including these. When a pending record existed, the failure
/// keeps its purpose and return path so the callback can still take the reader back.
pub async fn finish(search: &str) -> Result<Finished, Failure> {
    // Single use, and cleared before any early return: an authorization code must not
    // be replayable by a reload or a shared URL, and an abandoned attempt must not
    // leave a verifier sitting in storage.
    let record = pending::take();

    let params = web_sys::UrlSearchParams::new_with_str(search).map_err(|_| {
        Failure::for_pending(
            record.as_ref(),
            "The callback URL could not be read.".to_owned(),
        )
    })?;

    // Mastodon reports a refusal (the user pressed "Deny") as `error=access_denied`,
    // sometimes with a human-readable `error_description`.
    if let Some(error) = params.get("error") {
        let reason = params.get("error_description").unwrap_or(error);
        return Err(Failure::for_pending(
            record.as_ref(),
            format!("The instance did not authorize the app: {reason}"),
        ));
    }

    let code = params
        .get("code")
        .filter(|code| !code.is_empty())
        .ok_or_else(|| {
            Failure::for_pending(
                record.as_ref(),
                "The instance’s callback carried no authorization code.".to_owned(),
            )
        })?;
    let state = params.get("state").unwrap_or_default();

    let record = record.ok_or_else(|| {
        Failure::plain(
            "This sign-in did not start in this tab, so there is no pending request to compare \
             the instance’s answer against. Start again from the sign-in page."
                .to_owned(),
        )
    })?;
    // The CSRF check: only an instance that saw our authorization request can echo the
    // `state` this tab generated.
    if state != record.state {
        return Err(Failure::for_pending(
            Some(&record),
            "The callback’s `state` does not match this tab’s sign-in, so the answer \
                    was discarded. Start again from the sign-in page."
                .to_owned(),
        ));
    }

    let token = api::exchange_code(&record, &code, scopes_for(record.purpose))
        .await
        .map_err(|message| Failure::for_pending(Some(&record), message))?;
    Ok(Finished {
        host: record.host,
        token,
        purpose: record.purpose,
        account_id: record.account_id,
        return_to: (!record.return_to.is_empty()).then_some(record.return_to),
    })
}

/// Why the callback could not finish, with the flow context when this tab still had its
/// pending record.
#[derive(Debug)]
pub struct Failure {
    /// The reason, fit for an inline alert.
    pub message: String,
    /// The flow the callback belonged to, when a pending record named one.
    pub purpose: Option<Purpose>,
    /// The in-app path recorded for a return, when the flow recorded one.
    pub return_to: Option<String>,
}

impl Failure {
    fn plain(message: String) -> Self {
        Self {
            message,
            purpose: None,
            return_to: None,
        }
    }

    fn for_pending(record: Option<&pending::Pending>, message: String) -> Self {
        match record {
            Some(record) => Self {
                message,
                purpose: Some(record.purpose),
                return_to: (!record.return_to.is_empty()).then(|| record.return_to.clone()),
            },
            None => Self::plain(message),
        }
    }
}

/// What the callback learned, and what it is allowed to do with it.
#[derive(Debug)]
pub struct Finished {
    /// The instance the token belongs to.
    pub host: String,
    /// The access token.
    pub token: String,
    /// Whether this replaces the session, replaces its token for the same account, or only
    /// adds an admin grant.
    pub purpose: Purpose,
    /// The account an admin grant was requested for; empty for a sign-in or push upgrade.
    pub account_id: String,
    /// The in-app path to return to after an admin grant or push upgrade, when one was
    /// recorded.
    pub return_to: Option<String>,
}

/// The authorization URL, with `redirect_uri` percent-encoded by the `url` crate.
#[expect(
    clippy::too_many_arguments,
    reason = "OAuth authorize parameters belong together for one URL builder"
)]
fn authorize_url(
    endpoint: &Endpoint,
    client_id: &str,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
    scopes: &str,
    prompt: Option<&str>,
    login_hint: Option<&str>,
) -> Result<String, String> {
    let mut url = Url::parse(&endpoint.url("/oauth/authorize"))
        .map_err(|error| format!("Could not build the authorization URL: {error}"))?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("client_id", client_id)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("scope", scopes)
            .append_pair("code_challenge", challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", state);
        if let Some(prompt) = prompt.filter(|value| !value.trim().is_empty()) {
            pairs.append_pair("prompt", prompt);
        }
        if let Some(login_hint) = login_hint.filter(|value| !value.trim().is_empty()) {
            pairs.append_pair("login_hint", login_hint);
        }
    }
    Ok(url.into())
}

/// This page's origin, which the instance needs as the redirect target.
///
/// `file://` pages report the literal string `null`, which cannot be registered and
/// would make the redirect fail after consent — so it is refused up front.
fn origin() -> Result<String, String> {
    let origin = window()?.location().origin().unwrap_or_default();
    if origin.starts_with("https://") || origin.starts_with("http://") {
        Ok(origin)
    } else {
        Err(
            "This page’s origin cannot be used as a redirect target; serve the app over \
             http(s)."
                .to_owned(),
        )
    }
}

/// The browser window, or a message the user can act on.
fn window() -> Result<web_sys::Window, String> {
    web_sys::window().ok_or_else(|| "Sign-in needs a browser window.".to_owned())
}

#[cfg(test)]
mod tests;
