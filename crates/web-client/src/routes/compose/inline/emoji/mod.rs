//! Emoji for the composer: shortcode suggestions while typing, and a picker.
//!
//! Both the suggestions and the picker draw on the instance's own catalogue
//! (`/api/v1/custom_emojis`), which is the set Mastodon has cached — its own emoji plus
//! every federated emoji it has seen. Offering anything else would be offering a shortcode
//! that arrives as plain text. The shared bridge reader fetches it once per account and
//! qualifies every custom shortcode with the host that serves it, so the picker and the
//! suggestions offer the same canonical `:name@host:` token.
//!
//! What is left here is the part that is not markup: the token scanner and the text edit
//! that replaces a pending shortcode. The buttons and the suggestion list are the view's
//! ([`Suggestions`] is re-exported from there), because they are drawn the same way
//! wherever a composer appears.

use leptos::prelude::*;
use nodus_client_core::model::CustomEmoji;

pub use nodus_pages::pages::compose::inline::emoji::{complete, pending};

/// The catalogue, fetched the first time a composer needs it.
///
/// A signal rather than a local variable because the picker and the suggestion list read
/// the same list, and a second fetch would double the instance's largest metadata request.
/// The bridge merges the instance's rows into one app-lifetime list and applies the
/// canonical host-qualified shortcode rule.
pub fn catalogue() -> ReadSignal<Vec<CustomEmoji>> {
    crate::state::bridge::custom_emojis::catalogue()
}
