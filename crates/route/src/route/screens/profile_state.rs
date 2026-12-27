//! The states a profile screen paints while it cannot paint the profile itself.
//!
//! Loading and failure are separate from the profile page: a header with zero posts is
//! also what a genuinely empty profile looks like, so painting either before the first
//! posts read settles would report an incomplete account as a fact.

use leptos::prelude::*;

/// The placeholder while a profile or its first posts are still being read.
pub(super) fn loading(message: &'static str) -> AnyView {
    view! {
        <crate::Screen>
            <h1 class="text-lg font-semibold">"Profile"</h1>
            <p class="flex items-center gap-2 text-sm opacity-70" role="status">
                <span class="loading loading-spinner loading-xs"></span>
                {message}
            </p>
        </crate::Screen>
    }
    .into_any()
}

/// A profile read that failed, with a retry when the caller can ask again.
pub(super) fn failure(message: String, retry: Option<Callback<()>>) -> AnyView {
    view! {
        <crate::Screen>
            <h1 class="text-lg font-semibold">"Profile"</h1>
            <div class="alert alert-soft alert-error text-sm" role="alert">
                <span>{nodus_ui::capabilities::explain(Some(message))}</span>
                {retry.map(|retry| {
                    view! {
                        <button class="btn btn-sm" on:click=move |_| retry.run(())>"Retry"</button>
                    }
                })}
            </div>
        </crate::Screen>
    }
    .into_any()
}
