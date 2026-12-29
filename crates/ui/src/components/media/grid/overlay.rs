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
            class="group absolute inset-0 flex cursor-pointer items-center justify-center rounded-box bg-transparent focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-primary focus-visible:ring-4 focus-visible:ring-inset focus-visible:ring-primary"
            on:click=move |event| {
                #[cfg(target_arch = "wasm32")]
                {
                    event.prevent_default();
                    event.stop_propagation();
                }
                #[cfg(not(target_arch = "wasm32"))]
                let _ = &event;
                on_reveal.run(());
            }
        >
            <span class="rounded-box bg-base-300/90 px-3 py-1.5 text-center shadow-sm transition-transform hover:scale-105 group-focus-visible:scale-105 group-focus-visible:ring-2 group-focus-visible:ring-primary">
                <span class="block text-sm font-medium">"Sensitive content"</span>
                <span class="block text-xs opacity-70">{label}</span>
            </span>
        </button>
    }
}
