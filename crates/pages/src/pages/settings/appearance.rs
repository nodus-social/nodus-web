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

use crate::capabilities::admits_extensions;
use crate::components::panel::Panel;

/// The sentence a reader on an instance without the extension surface reads instead.
const ABSENT: &str = "The visual editor is served by Nodus, and this instance does not offer \
                      it. Your other appearance settings still work here.";

/// The door into the fullscreen layout editor, gated on Nodus's extension surface.
#[component]
pub fn LayoutEditorCard() -> impl IntoView {
    let at = crate::capabilities::serves();
    let served = move || admits_extensions(at.get().as_ref());
    view! {
        <Panel
            title="Layout & appearance"
            description="Arrange your navigation, categories and profile banners in the visual editor."
        >
            <Show
                when=served
                fallback=|| view! { <p class="text-sm opacity-60">{ABSENT}</p> }
            >
                <div class="flex flex-col gap-3">
                    <ul class="flex flex-col gap-1 text-sm opacity-80">
                        <li>"• Reorder and rename navigation categories"</li>
                        <li>"• Choose which sidebars and modules appear on desktop"</li>
                        <li>"• Upload or position custom profile banners"</li>
                    </ul>
                    <a href=STYLE_EDITOR_PATH class="btn btn-primary btn-sm w-fit">
                        "Open layout & appearance editor"
                    </a>
                </div>
            </Show>
        </Panel>
    }
}

#[cfg(test)]
mod tests {
    use leptos::prelude::*;

    use super::{ABSENT, LayoutEditorCard};
    use crate::capabilities::{Capabilities, provide_serves};

    /// The card painted under one capability answer, as both paints hand it over.
    fn painted(at: Option<Capabilities>) -> String {
        Owner::new().with(|| {
            provide_serves(Signal::stored(at));
            LayoutEditorCard().to_html()
        })
    }

    /// A Nodus instance publishing its list: the editor is its own surface, so the door is
    /// drawn and names the page it opens.
    #[test]
    fn a_nodus_answer_offers_the_editor_at_its_own_address() {
        let html = painted(Some(Capabilities::from_parts(
            "0.1.0",
            &["sync_token".to_owned()],
        )));
        assert!(html.contains("Layout &amp; appearance"), "{html}");
        assert!(
            html.contains("Arrange your navigation, categories and profile banners"),
            "{html}"
        );
        assert!(
            html.contains(r#"href="/settings/styling/editor""#),
            "{html}"
        );
        assert!(
            html.contains("Open layout &amp; appearance editor"),
            "{html}"
        );
        assert!(!html.contains(ABSENT), "{html}");
    }

    /// A probed baseline answer has no extension surface, so the reader gets the sentence
    /// instead of a link the editor would only answer with the same refusal.
    #[test]
    fn a_mastodon_answer_explains_that_the_editor_is_not_served() {
        let html = painted(Some(Capabilities::mastodon()));
        assert!(html.contains(ABSENT), "{html}");
        assert!(
            !html.contains(r#"href="/settings/styling/editor""#),
            "{html}"
        );
    }

    /// Nothing asked yet is not a refusal: the door stays, as every other gate here keeps it.
    #[test]
    fn an_unanswered_paint_keeps_the_door() {
        let html = painted(None);
        assert!(
            html.contains(r#"href="/settings/styling/editor""#),
            "{html}"
        );
        assert!(!html.contains(ABSENT), "{html}");
    }
}
