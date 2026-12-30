//! Sign-in: authorize against the instance, with token pasting as the fallback.
//!
//! The primary path is the browser flow in [`crate::state::oauth`]: register the
//! client, send the browser to the instance, come back through `/oauth/callback`.
//! The user never types a credential here — the instance's own consent page is the
//! only place a password is entered, and this app never sees it.
//!
//! The form itself is the shared page; this module owns the two requests and the state
//! each one reports through.

use leptos::prelude::*;

use crate::state::alive::Alive;
use crate::state::bridge::{actions, feed_ui, sign_in};
use crate::state::oauth;

/// The sign-in screen.
///
/// `note` says what the user was on their way to. Without it, clicking a rail link
/// while signed out looks like a dead button: every gated route renders this same
/// screen, so the address bar changes and nothing else appears to.
#[component]
pub fn SignIn(#[prop(optional)] note: Option<&'static str>) -> impl IntoView {
    let local_host = crate::state::runtime::runtime().public_host().or_else(|| {
        web_sys::window()
            .and_then(|window| window.location().host().ok())
            .filter(|host| !host.trim().is_empty())
    });
    // One signal for the instance: both forms point at the same instance, and an
    // address typed into either field is what the other submits.
    let host = RwSignal::new(local_host.clone().unwrap_or_default());
    let token = RwSignal::new(String::new());
    let auth_user = RwSignal::new(None::<String>);
    let authorize_error = RwSignal::new(None::<String>);
    let token_error = RwSignal::new(None::<String>);
    let authorizing = RwSignal::new(false);
    let pasting = RwSignal::new(false);
    // A stored session that failed to restore explains itself here, where the user
    // can act on it.
    let startup_error = feed_ui().error;
    let alive = Alive::new();
    // Hidden until the anonymous instance document says registrations are open; any
    // failure leaves it hidden rather than offering a door the instance will refuse.
    let (create_account, set_create_account) = signal(false);

    if local_host.is_some() {
        wasm_bindgen_futures::spawn_local(async move {
            let open = actions::public_registrations_open().await;
            alive.if_alive(|| set_create_account.set(open));
        });
        wasm_bindgen_futures::spawn_local(async move {
            use wasm_bindgen::JsCast as _;
            let Some(window) = web_sys::window() else {
                return;
            };
            let init = web_sys::RequestInit::new();
            init.set_method("GET");
            init.set_credentials(web_sys::RequestCredentials::SameOrigin);
            let Ok(request) = web_sys::Request::new_with_str_and_init("/auth/session", &init)
            else {
                return;
            };
            let Ok(response) =
                wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request)).await
            else {
                return;
            };
            let Ok(response) = response.dyn_into::<web_sys::Response>() else {
                return;
            };
            if !response.ok() {
                return;
            }
            let Ok(promise) = response.text() else {
                return;
            };
            let Ok(text) = wasm_bindgen_futures::JsFuture::from(promise).await else {
                return;
            };
            let Some(body) = text.as_string() else {
                return;
            };
            #[derive(serde::Deserialize)]
            struct AuthSession {
                username: String,
            }
            if let Ok(session) = serde_json::from_str::<AuthSession>(&body) {
                let username = session.username.trim().to_owned();
                if !username.is_empty() {
                    alive.if_alive(|| auth_user.set(Some(username)));
                }
            }
        });
    }

    let authorize = move |()| {
        if authorizing.get_untracked() {
            return;
        }
        authorizing.set(true);
        authorize_error.set(None);
        let host = host.get_untracked();
        wasm_bindgen_futures::spawn_local(async move {
            // `Ok` means the browser is already navigating to the instance, so the
            // spinner deliberately stays on: putting the button back would invite a
            // second authorization request while the first is in flight.
            if let Err(message) = oauth::begin(&host).await {
                alive.if_alive(|| {
                    authorize_error.set(Some(message));
                    authorizing.set(false);
                });
            }
        });
    };

    let continue_target = local_host.clone();
    let continue_auth = move |()| {
        if authorizing.get_untracked() {
            return;
        }
        let Some(target) = continue_target.clone() else {
            return;
        };
        authorizing.set(true);
        authorize_error.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(message) = oauth::begin(&target).await {
                alive.if_alive(|| {
                    authorize_error.set(Some(message));
                    authorizing.set(false);
                });
            }
        });
    };

    let switch_target = local_host.clone();
    let switch_auth = move |()| {
        if authorizing.get_untracked() {
            return;
        }
        let Some(target) = switch_target.clone() else {
            return;
        };
        authorizing.set(true);
        authorize_error.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(message) = oauth::begin_add_account(&target).await {
                alive.if_alive(|| {
                    authorize_error.set(Some(message));
                    authorizing.set(false);
                });
            }
        });
    };

    let submit_token = move |()| {
        if pasting.get_untracked() {
            return;
        }
        pasting.set(true);
        token_error.set(None);
        let host = host.get_untracked();
        let token = token.get_untracked();
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(message) = sign_in(&host, &token).await {
                alive.if_alive(|| token_error.set(Some(message)));
            }
            alive.if_alive(|| pasting.set(false));
        });
    };

    view! {
        <nodus_pages::pages::sign_in::SignInPageWithRegistration
            note=note.map(str::to_owned)
            host=Signal::derive(move || host.get())
            token=Signal::derive(move || token.get())
            authorizing=Signal::derive(move || authorizing.get())
            pasting=Signal::derive(move || pasting.get())
            authorize_error=Signal::derive(move || authorize_error.get())
            token_error=Signal::derive(move || token_error.get())
            startup_error=Signal::derive(move || startup_error.get())
            on_host=Some(Callback::new(move |value: String| host.set(value)))
            on_token=Some(Callback::new(move |value: String| token.set(value)))
            on_authorize=Some(Callback::new(authorize))
            on_token_submit=Some(Callback::new(submit_token))
            auth_user=Some(Signal::derive(move || auth_user.get()))
            local_host=local_host
            on_continue_auth=Some(Callback::new(continue_auth))
            on_switch_auth=Some(Callback::new(switch_auth))
            create_account=Some(Signal::derive(move || create_account.get()))
        />
    }
}
