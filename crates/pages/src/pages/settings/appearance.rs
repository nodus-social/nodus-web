//! The Appearance section's door into the layout editor.
//!
//! Navigation, categories and the profile banners are arranged in the fullscreen editor at
//! [`STYLE_EDITOR_PATH`], which is a page of its own rather than a card in this section, so
//! without a door here the editor is reachable only by typing its address. The editor saves
//! through `nodus-backend`'s per-account metadata, which no other protocol answers, so the
//! door is gated on the extension answer both paints negotiated instead of drawn for every
//! server: a reader whose instance does not serve it reads that sentence rather than
//! following a link to the editor's own explanation.

use leptos::prelude::*;
use nodus_web::shared::router::STYLE_EDITOR_PATH;

use crate::components::panel::Panel;

/// The door into the fullscreen layout editor — available for all instances (Nodus,
/// Mastodon, Misskey, Pleroma, GoToSocial).
#[component]
pub fn LayoutEditorCard() -> impl IntoView {
    view! {
        <Panel
            title="Layout & appearance"
            description="Arrange your navigation, categories and sidebar modules in the visual editor."
        >
            <div class="flex flex-col gap-3">
                <ul class="flex flex-col gap-1 text-sm opacity-80">
                    <li>"• Reorder and rename navigation categories"</li>
                    <li>"• Choose which sidebars and modules appear on desktop"</li>
                </ul>
                <a href=STYLE_EDITOR_PATH class="btn btn-primary btn-sm w-fit">
                    "Open layout & appearance editor"
                </a>
            </div>
        </Panel>
    }
}

#[cfg(test)]
mod tests {
    use leptos::prelude::*;

    use super::LayoutEditorCard;
    use crate::capabilities::{Capabilities, provide_serves};

    /// The card painted under one capability answer, as both paints hand it over.
    fn painted(at: Option<Capabilities>) -> String {
        Owner::new().with(|| {
            provide_serves(Signal::stored(at));
            LayoutEditorCard().to_html()
        })
    }

    #[test]
    fn a_nodus_answer_offers_the_editor_at_its_own_address() {
        let html = painted(Some(Capabilities::from_parts(
            "0.1.0",
            &["sync_token".to_owned()],
        )));
        assert!(html.contains("Layout &amp; appearance"), "{html}");
        assert!(
            html.contains(r#"href="/settings/styling/editor""#),
            "{html}"
        );
        assert!(
            html.contains("Open layout &amp; appearance editor"),
            "{html}"
        );
    }

    #[test]
    fn a_mastodon_answer_also_offers_the_layout_editor() {
        let html = painted(Some(Capabilities::mastodon()));
        assert!(
            html.contains(r#"href="/settings/styling/editor""#),
            "{html}"
        );
    }

    #[test]
    fn an_unanswered_paint_keeps_the_door() {
        let html = painted(None);
        assert!(
            html.contains(r#"href="/settings/styling/editor""#),
            "{html}"
        );
    }
}
