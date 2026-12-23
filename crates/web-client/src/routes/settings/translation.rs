//! The reader's browser-local automatic translation switch.
//!
//! The preference itself lives in `nodus_ui::translation`, shared with the status bodies
//! that act on it; this card only paints the signal and forwards the change.

use leptos::prelude::*;
use nodus_pages::pages::settings::translation::TranslationCard as SharedTranslationCard;

/// Automatically translate posts, with per-post undo remembered in this browser.
#[component]
pub(super) fn TranslationCard() -> impl IntoView {
    let automatic = Signal::derive(nodus_ui::translation::auto_enabled);
    view! {
        <SharedTranslationCard
            automatic=automatic
            on_toggle=Some(Callback::new(nodus_ui::translation::set_auto))
        />
    }
}
