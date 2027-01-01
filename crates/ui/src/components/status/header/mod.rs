//! The author line of a status, shared by the server paint and the client mount.
//!
//! The line sits at the top of every card, so the two paints must agree on it to the pixel:
//! the avatar and the names reserve the same boxes on both, and the timestamp stays on the
//! right instead of dropping under the names when the client boots.
//!
//! Everything the line would otherwise look up — the profile address, the thread address,
//! the age in words — arrives as a prop. This crate reads no router and no clock, which is
//! what lets the server paint the same tree it hands to the browser.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Status;

use crate::AccountIdentity;

/// Who wrote a status, and when.
///
/// The anchors carry real `href`s, so the server's paint is already a working link. On the
/// client `on_navigate` turns a press into a step inside the app; when it is absent the
/// browser's default is left alone.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn StatusHeader(
    /// The status this line introduces.
    status: Status,
    /// The publication time in words ("3h"), from [`crate::relative_age`].
    age: String,
    /// Where the author's profile lives.
    author_path: String,
    /// Where the post's own page lives.
    thread_path: String,
    /// Follows one of those addresses inside the app.
    #[prop(optional)]
    on_navigate: Option<Callback<String>>,
) -> impl IntoView {
    let account = status.account.clone();
    let pinned = status.pinned == Some(true);
    let thread = StoredValue::new(thread_path.clone());
    let trailing: Option<ChildrenFn> = pinned.then(|| {
        Arc::new(|| {
            view! {
                <span class="badge badge-outline badge-xs" title="Pinned post">"Pinned"</span>
            }
            .into_any()
        }) as ChildrenFn
    });

    view! {
        <header class="flex items-center gap-3">
            <AccountIdentity
                account=account
                href=author_path
                on_open=on_navigate
                inline=true
                role_limit=3
                trailing=trailing
            />
            <a
                class="rounded-sm px-0.5 -mx-0.5 text-xs whitespace-nowrap opacity-50 hover:underline focus-visible:bg-primary/10 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary"
                href=thread_path
                data-relative-age=""
                data-created-at=status.created_at.clone()
                on:click=move |event| follow_click(&event, thread, on_navigate)
            >
                {age}
            </a>
        </header>
    }
}

/// Follows an anchor inside the app when there is a callback for it.
///
/// Without one the press is left alone: the `href` is the whole answer, which is what the
/// server's paint relies on (it emits no listener at all, and the client always passes a
/// callback here). The non-wasm build keeps a use of `event` so the listener argument is
/// not reported as unused on the target that has no `prevent_default`.
fn follow_click(
    event: &leptos::ev::MouseEvent,
    path: StoredValue<String>,
    on_navigate: Option<Callback<String>>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    if let Some(on_navigate) = on_navigate {
        #[cfg(target_arch = "wasm32")]
        event.prevent_default();
        on_navigate.run(path.get_value());
    }
}

#[cfg(test)]
mod tests;
