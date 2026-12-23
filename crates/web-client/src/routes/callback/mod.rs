//! The instance's OAuth callback: finish the flow, then hand the token to the bridge.
//!
//! This screen exists while the app is still signed out — it is the only place that
//! can turn an authorization code into a session — so `main.rs` renders it before
//! the signed-in gate.

use leptos::prelude::*;

use crate::router::{Route, navigate, navigate_href};
use crate::state::alive::Alive;
use crate::state::bridge;
use crate::state::oauth;

/// The callback screen.
#[component]
pub fn Callback() -> impl IntoView {
    let error = RwSignal::new(None::<String>);

    // Read the query string before anything else: the exchange is async, and the
    // address bar is stripped right after so a reload cannot replay the code.
    let search = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default();
    strip_query();

    // The exchange outlives this screen whenever the operator navigates away while it
    // runs, so the failure branch has to check before it writes.
    let alive = Alive::new();

    wasm_bindgen_futures::spawn_local(async move {
        match oauth::finish(&search).await {
            Ok(finished) if finished.purpose == oauth::Purpose::Admin => {
                match bridge::keep_admin_token(
                    &finished.host,
                    &finished.account_id,
                    &finished.token,
                )
                .await
                {
                    // Back to the screen that asked, where the panels now answer. A path
                    // that is not an internal absolute path is ignored rather than passed
                    // to the history API.
                    Ok(()) => match finished.return_to.as_deref() {
                        Some(path) if oauth::safe_return_to(path) => navigate_href(path),
                        _ => navigate(Route::Settings(crate::router::SECTION_DEFAULT.to_owned())),
                    },
                    Err(message) => alive.if_alive(|| error.set(Some(message))),
                }
            }
            Ok(finished) if finished.purpose == oauth::Purpose::PushUpgrade => {
                let destination = push_destination(finished.return_to.as_deref());
                // Not `sign_in`: a scope the reader asked to add must not be able to sign
                // them in as whoever answered the instance's consent page.
                match bridge::sign_in_same_account(&finished.host, &finished.token).await {
                    Ok(()) => navigate_href(&destination),
                    Err(message) => alive.if_alive(|| {
                        bridge::push::record_upgrade_failure(&bridge::push::upgrade_failure(
                            &message,
                        ));
                        navigate_href(&destination);
                    }),
                }
            }
            Ok(finished) => {
                let (host, token) = (finished.host, finished.token);
                // `sign_in` verifies the token against the instance, installs the SDK
                // and persists the session itself; saving it again here would only
                // write the same two lines twice.
                match bridge::sign_in(&host, &token).await {
                    Ok(()) => navigate(Route::Feed),
                    Err(message) => alive.if_alive(|| error.set(Some(message))),
                }
            }
            Err(failure) if failure.purpose == Some(oauth::Purpose::PushUpgrade) => {
                alive.if_alive(|| {
                    bridge::push::record_upgrade_failure(&bridge::push::upgrade_failure(
                        &failure.message,
                    ));
                    navigate_href(&push_destination(failure.return_to.as_deref()));
                });
            }
            Err(failure) => alive.if_alive(|| error.set(Some(failure.message))),
        }
    });

    view! {
        <nodus_ui::Screen width=nodus_ui::Width::Narrow>
            <nodus_pages::pages::signing_in::SigningIn
                error=error
                back=Some(Route::Feed.path())
                on_back=Callback::new(move |()| navigate(Route::Feed))
            />
        </nodus_ui::Screen>
    }
}

/// Where a push upgrade returns: the screen that asked when the pending record carried a
/// safe in-app path, otherwise notification settings. The current session is still on
/// screen during the upgrade, so a refusal must land back there rather than on a dead end.
fn push_destination(return_to: Option<&str>) -> String {
    match return_to {
        Some(path) if oauth::safe_return_to(path) => path.to_owned(),
        _ => Route::Settings("notifications".to_owned()).path(),
    }
}

/// Rewrites the address bar to the bare callback path, dropping `?code=…`.
///
/// The code is single-use and must not survive a reload, a bookmark or a shared URL.
/// `replace_state_with_url` rather than `push_state_with_url` so Back does not land
/// on it either.
fn strip_query() {
    if let Some(window) = web_sys::window() {
        if let Ok(history) = window.history() {
            let path = Route::OauthCallback.path();
            let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::push_destination;
    use crate::router::Route;

    #[test]
    fn a_push_upgrade_returns_to_the_path_that_asked() {
        let asked = Route::Settings("notifications".to_owned()).path();
        assert_eq!(push_destination(Some(&asked)), asked);
    }

    #[test]
    fn a_missing_or_external_return_path_falls_back_to_notification_settings() {
        let fallback = Route::Settings("notifications".to_owned()).path();
        assert_eq!(push_destination(None), fallback);
        assert_eq!(push_destination(Some("//evil.example/settings")), fallback);
        assert_eq!(
            push_destination(Some("https://evil.example/settings")),
            fallback
        );
    }
}
