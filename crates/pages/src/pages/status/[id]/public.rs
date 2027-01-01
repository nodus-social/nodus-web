//! A post opened from a shared link, with no session.
//!
//! The document is read-only on purpose: every verb in the card needs a token, and pretending
//! otherwise would offer buttons that cannot work. What a visitor gets is the post, its thread,
//! and one honest sentence about signing in.
//!
//! Two screens live here because the address decides between them: an address with no host has
//! nowhere to read from, so it asks for one; once there is a host, the caller's two reads fill
//! the article and this file paints it. Nothing here reads a URL, a clock or a transport.

use leptos::prelude::*;
use nodus_client_core::model::Status;

use crate::media_grid::GalleryMode;

/// Asks which instance a host-less link should be read from.
///
/// The form travels with the reader: the id is local to an instance, so guessing one would
/// open the wrong post. `typed` is the host as it has been typed; with no callbacks the field
/// and the button are still there, disabled.
#[component]
pub fn HostForm(
    /// What the reader has typed into the host field.
    #[prop(into)]
    typed: Signal<String>,
    /// Reports the host as it changes.
    #[prop(optional)]
    on_input: Option<Callback<String>>,
    /// Reads the post from the typed host.
    #[prop(optional)]
    on_read: Option<Callback<()>>,
) -> impl IntoView {
    let unreadable = on_read.is_none();

    view! {
        <form
            class="card bg-base-100 shadow-sm"
            on:submit=move |event| {
                stop_submit(&event);
                if let Some(on_read) = on_read {
                    on_read.run(());
                }
            }
        >
            <div class="card-body gap-3">
                <h1 class="card-title text-base">"Read This Post"</h1>
                <p class="text-sm opacity-70">
                    "A post id only means something on the instance that issued it. Name the instance to read from."
                </p>
                <input
                aria-label="Instance domain"
                    class="input input-sm w-full"
                    placeholder="mastodon.example"
                    prop:value=move || typed.get()
                    disabled=on_input.is_none()
                    on:input=move |event| {
                        if let Some(on_input) = on_input {
                            on_input.run(event_target_value(&event));
                        }
                    }
                />
                <button class="btn btn-primary btn-sm self-end" type="submit" disabled=unreadable>
                    "Read post"
                </button>
            </div>
        </form>
    }
}

/// One post and its thread, read anonymously from the instance that hosts it.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn PublicThreadPage(
    /// The instance the post is read from.
    host: String,
    /// The post, once it has arrived.
    #[prop(into)]
    status: Signal<Option<Status>>,
    /// The statuses above it, oldest first.
    #[prop(into)]
    ancestors: Signal<Vec<Status>>,
    /// The answers under it.
    #[prop(into)]
    replies: Signal<Vec<Status>>,
    /// Whether the post is still on its way.
    loading: Signal<bool>,
    /// The last refusal, when the read had one.
    error: Signal<Option<String>>,
    /// How old a status is, in words, from the caller's clock.
    age_of: Callback<String, String>,
) -> impl IntoView {
    let _ = loading;
    view! {
        <article class="flex flex-col gap-3">
            <p class="text-xs opacity-60">
                {format!("Reading {host} without signing in. Public posts only.")}
            </p>

            <Show when=move || error.get().is_some()>
                <div class="alert alert-warning text-sm">
                    {move || error.get().unwrap_or_default()}
                </div>
            </Show>

            <For each=move || ancestors.get() key=|status| status.id.clone() let:status>
                <ReadOnly status=status age_of=age_of is_thread_focal=false/>
            </For>

            {move || {
                status.get().map(|status| view! {
                    <section
                        class="rounded-box border border-primary/30 bg-base-200/20 p-2 sm:p-3"
                        data-public-thread-focal=""
                        aria-label="Post"
                    >
                        <ReadOnly status=status age_of=age_of is_thread_focal=true/>
                    </section>
                })
            }}

            <Show when=move || !replies.get().is_empty()>
                <section
                    class="ml-3 border-l-2 border-base-300 pl-3 sm:ml-5 sm:pl-4"
                    data-public-thread-replies=""
                    aria-label="Replies"
                >
                    <h2 class="mb-2 text-sm font-medium opacity-70">"Replies"</h2>
                    <For each=move || replies.get() key=|status| status.id.clone() let:status>
                        <ReadOnly status=status age_of=age_of is_thread_focal=false/>
                    </For>
                </section>
            </Show>

            <p class="mt-2 text-xs opacity-60">
                "Sign in from the home screen to reply, boost or favourite."
            </p>
        </article>
    }
}

/// A post rendered without any action that needs a token.
#[component]
fn ReadOnly(
    status: Status,
    age_of: Callback<String, String>,
    #[prop(default = false)] is_thread_focal: bool,
) -> impl IntoView {
    let created_at = status
        .reblog
        .as_ref()
        .map_or(status.created_at.as_str(), |inner| {
            inner.created_at.as_str()
        })
        .to_owned();
    let age = age_of.run(created_at);
    let boosted_age = status
        .reblog
        .as_ref()
        .map(|_| age_of.run(status.created_at.clone()));
    let mut props =
        crate::status_card::StatusCardProps::read_only(status, age, boosted_age, GalleryMode::Full);
    props.is_thread_focal = is_thread_focal;
    crate::status_card::StatusCard(props)
}

/// Keeps a submit from reloading the page, on the target that has a page to reload.
fn stop_submit(event: &leptos::ev::SubmitEvent) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    event.prevent_default();
}
