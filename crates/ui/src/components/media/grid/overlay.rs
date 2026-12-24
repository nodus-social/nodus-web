//! The label and click target over sensitive media.
//!
//! Shared by status bodies and quoted posts so the wording and the cover can never drift
//! between the two surfaces that gate media.

use leptos::prelude::*;

/// A sensitive-media cover with the same label everywhere media is gated.
#[component]
pub fn SensitiveOverlay(
    /// The attachment count sentence, e.g. `Show 3 attachments`.
    label: String,
    /// Reveals the media behind the cover.
    on_reveal: Callback<()>,
) -> impl IntoView {
    // Only a label and a click target: the sharpest thing on screen should not be the
    // overlay, and a veil over a blur reads as a bug rather than a gate.
    view! {
        <button
            type="button"
            class="absolute inset-0 flex cursor-pointer items-center justify-center bg-transparent"
            on:click=move |_| on_reveal.run(())
        >
            <span class="rounded-box bg-base-300/90 px-3 py-1.5 text-center shadow-sm transition-transform hover:scale-105">
                <span class="block text-sm font-medium">"Sensitive content"</span>
                <span class="block text-xs opacity-70">{label}</span>
            </span>
        </button>
    }
}
