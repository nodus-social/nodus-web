//! Turning the session a browser already holds into one that can do more, without turning it
//! into a different account.
//!
//! The push-scope upgrade leaves this document for the instance's own consent page, which
//! answers for whoever that browser happens to be logged in as there — not necessarily the
//! account this app is signed in as. A button that asks for one scope must never swap the
//! identity behind it, so the new token's account is read before anything is installed or
//! stored.

use nodus_client_sdk::instance_api::Instance;

use super::super::{provider, session_identity};
use super::{probe_account, sign_in};
use crate::state::oauth::Endpoint;

/// Signs in with `token` for the account this browser is already signed in as on `host`.
///
/// The session is replaced only once the instance itself has named the token's account and
/// it is the one on screen. Every other answer leaves the stored session, the SDK and the
/// screen exactly as they were, so a refusal costs the reader nothing.
///
/// The owner of the token is asked for here and again inside [`sign_in`], which proves the
/// token through the SDK before installing it; one extra request on an explicit upgrade buys
/// a check that no later session change can undo.
///
/// # Errors
///
/// A message fit for an inline alert: no session to upgrade, a host that is not the one the
/// session lives on, an unparseable host, a token the instance rejected, or a token the
/// instance issued for another account than the one signed in.
pub async fn sign_in_same_account(host: &str, token: &str) -> Result<(), String> {
    let Some((active_host, active_account)) = session_identity() else {
        return Err(
            "this browser has no session to add push notifications to, so reload the page and \
             choose “Allow push notifications” again"
                .to_owned(),
        );
    };
    let endpoint = crate::state::oauth::normalise_host(host)?;
    if endpoint.host != active_host {
        return Err(format!(
            "the permission came back for {}, and this browser is signed in on {active_host}",
            endpoint.host
        ));
    }
    if token_account(&endpoint, token).await? != active_account {
        return Err(
            "the instance approved a different account than the one signed in here".to_owned(),
        );
    }
    sign_in(&endpoint.host, token).await
}

/// The account an access token belongs to, as the instance itself answers it.
///
/// The probe is the one [`sign_in`] makes, on the same throwaway transport: a token the
/// instance refuses is reported here, before anything about the session has moved.
async fn token_account(endpoint: &Endpoint, token: &str) -> Result<String, String> {
    let instance = Instance::parse(&endpoint.url("")).map_err(|error| error.to_string())?;
    provider::watch(&instance);
    let protocol = provider::ensure().await;
    let account = probe_account(&instance, token, protocol).await?;
    Ok(account.id)
}
