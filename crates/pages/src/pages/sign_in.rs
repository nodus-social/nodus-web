//! The sign-in screen, painted by both sides.
//!
//! The instance field, the browser flow and the token escape hatch are markup; what the
//! caller owns is the address being typed, whether a request is in flight, and the words
//! that came back. The server paints the same form with every verb absent.

use leptos::prelude::*;

use crate::components::screen::{Screen, Width};

/// Sign in against an instance, with token pasting folded away.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one form: every path has to be readable together"
)]
pub fn SignInPage(
    #[prop(optional_no_strip)] note: Option<String>,
    #[prop(into)] host: Signal<String>,
    #[prop(into)] token: Signal<String>,
    #[prop(into)] authorizing: Signal<bool>,
    #[prop(into)] pasting: Signal<bool>,
    #[prop(into)] authorize_error: Signal<Option<String>>,
    #[prop(into)] token_error: Signal<Option<String>>,
    #[prop(into)] startup_error: Signal<Option<String>>,
    #[prop(optional_no_strip)] on_host: Option<Callback<String>>,
    #[prop(optional_no_strip)] on_token: Option<Callback<String>>,
    #[prop(optional_no_strip)] on_authorize: Option<Callback<()>>,
    #[prop(optional_no_strip)] on_token_submit: Option<Callback<()>>,
    #[prop(optional_no_strip)] auth_user: Option<Signal<Option<String>>>,
    #[prop(optional_no_strip)] local_host: Option<String>,
    #[prop(optional_no_strip)] on_continue_auth: Option<Callback<()>>,
    #[prop(optional_no_strip)] on_switch_auth: Option<Callback<()>>,
) -> impl IntoView {
    let idle = move || !authorizing.get() && !pasting.get();
    let primary = |on: bool| {
        if on {
            "btn btn-primary"
        } else {
            "btn btn-outline"
        }
    };
    let has_local_host = local_host.is_some();
    let local_host_label = local_host.unwrap_or_else(|| "this instance".to_owned());
    // The server paints with no provider and therefore keeps the link hidden; only a
    // caller that read `registrations.enabled` as true provides a true signal.
    let show_create_account =
        use_context::<Signal<bool>>().unwrap_or_else(|| Signal::stored(false));

    view! {
        <Screen width=Width::Narrow>
            <div class="card border border-base-300 bg-base-100 shadow-sm">
                <div class="card-body gap-4">
                    <h1 class="card-title">"Sign In"</h1>
                    {note.map(|note| view! { <p class="text-sm font-medium">{note}</p> })}
                    {auth_user.map(|auth_user| {
                        let label = StoredValue::new(local_host_label.clone());
                        view! {
                            <Show when=move || auth_user.get().is_some()>
                                {move || {
                                    auth_user.get().map(|username| {
                                        let who = format!("@{username}");
                                        let banner = label.with_value(|label| {
                                            format!("Already signed in on {label} as {who}")
                                        });
                                        let continue_label = format!("Continue as {who}");
                                        view! {
                                            <div class="flex flex-col gap-2 rounded-box border border-base-300 bg-base-200 p-3">
                                                <p class="text-sm font-medium">{banner}</p>
                                                <div class="flex flex-wrap items-center gap-2">
                                                    <button
                                                        type="button"
                                                        class=primary(true)
                                                        disabled=move || !idle()
                                                        on:click=move |_| {
                                                            if let Some(cb) = on_continue_auth {
                                                                cb.run(());
                                                            }
                                                        }
                                                    >
                                                        {continue_label}
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="btn btn-ghost btn-sm"
                                                        disabled=move || !idle()
                                                        on:click=move |_| {
                                                            if let Some(cb) = on_switch_auth {
                                                                cb.run(());
                                                            }
                                                        }
                                                    >
                                                        "Use another account"
                                                    </button>
                                                    <a class="btn btn-ghost btn-sm" href="/auth/account">
                                                        "Manage account"
                                                    </a>
                                                </div>
                                            </div>
                                        }
                                    })
                                }}
                            </Show>
                        }
                    })}
                    <p class="text-sm opacity-70">
                        "Authorize this app on your instance. Approval happens on your instance’s own page, and the access token it returns can be revoked there at any time."
                    </p>
                    <form
                        class="flex flex-col gap-3"
                        on:submit=move |event| {
                            event.prevent_default();
                            if let Some(on_authorize) = on_authorize {
                                on_authorize.run(());
                            }
                        }
                    >
                        <label class="form-control w-full">
                            <span class="label-text mb-1 text-sm">"Instance"</span>
                            <input
                                class="input input-bordered w-full"
                                type="text"
                                placeholder="mastodon.social"
                                autocomplete="url"
                                prop:value=move || host.get()
                                on:input=move |event| {
                                    if let Some(on_host) = on_host {
                                        on_host.run(event_target_value(&event));
                                    }
                                }
                                disabled=move || !idle()
                            />
                        </label>
                        <button
                            class=move || {
                                let has_session =
                                    auth_user.is_some_and(|user| user.get().is_some());
                                format!("{} mt-2", primary(!has_session))
                            }
                            type="submit"
                            disabled=move || !idle()
                        >
                            <Show when=move || authorizing.get()>
                                <span class="loading loading-spinner loading-xs"></span>
                            </Show>
                            "Authorize"
                        </button>
                    </form>
                    {move || {
                        authorize_error
                            .get()
                            .or_else(|| startup_error.get())
                            .map(|message| {
                                view! {
                                    <div class="alert alert-soft alert-error text-sm" role="alert">
                                        <span>{message}</span>
                                    </div>
                                }
                            })
                    }}
                    <details class="mt-2 border-t border-base-300 pt-3">
                        <summary class="cursor-pointer text-sm opacity-70">
                            "Advanced: sign in with an access token"
                        </summary>
                        <p class="mt-2 text-xs opacity-60">
                            "For an instance that does not support browser sign-in. Create a token in your instance’s development settings with the read, write and follow scopes, then paste it here."
                        </p>
                        <form
                            class="mt-2 flex flex-col gap-3"
                            on:submit=move |event| {
                                event.prevent_default();
                                if let Some(on_token_submit) = on_token_submit {
                                    on_token_submit.run(());
                                }
                            }
                        >
                            <label class="form-control w-full">
                                <span class="label-text mb-1 text-sm">"Instance"</span>
                                <input
                                    class="input input-bordered input-sm w-full"
                                    type="text"
                                    placeholder="mastodon.social"
                                    autocomplete="url"
                                    prop:value=move || host.get()
                                    on:input=move |event| {
                                        if let Some(on_host) = on_host {
                                            on_host.run(event_target_value(&event));
                                        }
                                    }
                                    disabled=move || !idle()
                                />
                            </label>
                            <label class="form-control w-full">
                                <span class="label-text mb-1 text-sm">"Access token"</span>
                                <input
                                    class="input input-bordered w-full"
                                    type="password"
                                    autocomplete="off"
                                    prop:value=move || token.get()
                                    on:input=move |event| {
                                        if let Some(on_token) = on_token {
                                            on_token.run(event_target_value(&event));
                                        }
                                    }
                                    disabled=move || !idle()
                                />
                            </label>
                            <button
                                class="btn btn-secondary mt-1"
                                type="submit"
                                disabled=move || !idle()
                            >
                                <Show when=move || pasting.get()>
                                    <span class="loading loading-spinner loading-xs"></span>
                                </Show>
                                "Sign In With Token"
                            </button>
                        </form>
                        {move || {
                            token_error
                                .get()
                                .map(|message| {
                                    view! {
                                        <div class="alert alert-soft alert-error mt-2 text-sm" role="alert">
                                            <span>{message}</span>
                                        </div>
                                    }
                                })
                        }}
                    </details>
                    {has_local_host.then(move || {
                        view! {
                            <div class="flex flex-wrap gap-3 border-t border-base-300 pt-3 text-xs opacity-80">
                                {move || show_create_account.get().then(|| view! {
                                    <a class="link link-hover" href="/auth/register?return_to=/sign-in">
                                        "Create account"
                                    </a>
                                })}
                                <a class="link link-hover" href="/auth/password/reset">
                                    "Forgot password?"
                                </a>
                            </div>
                        }
                    })}
                </div>
            </div>
        </Screen>
    }
}

/// The sign-in screen with the registration link controlled by its caller.
///
/// Kept beside [`SignInPage`] rather than added as a field of its props so the server's
/// existing literal paint keeps compiling while still defaulting the link to hidden. The
/// caller passes the result of the anonymous `registrations.enabled` read.
#[component]
pub fn SignInPageWithRegistration(
    #[prop(optional_no_strip)] note: Option<String>,
    #[prop(into)] host: Signal<String>,
    #[prop(into)] token: Signal<String>,
    #[prop(into)] authorizing: Signal<bool>,
    #[prop(into)] pasting: Signal<bool>,
    #[prop(into)] authorize_error: Signal<Option<String>>,
    #[prop(into)] token_error: Signal<Option<String>>,
    #[prop(into)] startup_error: Signal<Option<String>>,
    #[prop(optional_no_strip)] on_host: Option<Callback<String>>,
    #[prop(optional_no_strip)] on_token: Option<Callback<String>>,
    #[prop(optional_no_strip)] on_authorize: Option<Callback<()>>,
    #[prop(optional_no_strip)] on_token_submit: Option<Callback<()>>,
    #[prop(optional_no_strip)] auth_user: Option<Signal<Option<String>>>,
    #[prop(optional_no_strip)] local_host: Option<String>,
    #[prop(optional_no_strip)] on_continue_auth: Option<Callback<()>>,
    #[prop(optional_no_strip)] on_switch_auth: Option<Callback<()>>,
    /// Whether the anonymous instance document reported registrations open.
    #[prop(optional_no_strip)]
    create_account: Option<Signal<bool>>,
) -> impl IntoView {
    let show_create_account =
        Signal::derive(move || create_account.is_some_and(|signal| signal.get()));
    provide_context(show_create_account);
    view! {
        <SignInPage
            note=note
            host=host
            token=token
            authorizing=authorizing
            pasting=pasting
            authorize_error=authorize_error
            token_error=token_error
            startup_error=startup_error
            on_host=on_host
            on_token=on_token
            on_authorize=on_authorize
            on_token_submit=on_token_submit
            auth_user=auth_user
            local_host=local_host
            on_continue_auth=on_continue_auth
            on_switch_auth=on_switch_auth
        />
    }
}

#[cfg(test)]
mod tests;
