//! Plain text with the author's custom emoji drawn inline.
//!
//! Display names arrive as plain text, never HTML: `:shortcode:` tokens are the only markup
//! they carry. Escaping the text before expanding only those tokens keeps a hostile display
//! name from becoming markup while still drawing the emoji the author's instance declared.
//! Without emoji the text is drawn as a plain text node, so a name with no emoji keeps the
//! markup it always had.

use leptos::prelude::*;
use nodus_client_core::model::CustomEmoji;

/// Text whose custom emoji tokens are rendered as images.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn EmojiText(
    /// The plain text to show.
    text: String,
    /// The custom emoji the author's instance declared for this text.
    emojis: Vec<CustomEmoji>,
) -> impl IntoView {
    if emojis.is_empty() {
        return view! { {text} }.into_any();
    }
    let html = crate::html::text_with_emojis(&text, &emojis);
    view! { <span inner_html=html></span> }.into_any()
}

#[cfg(test)]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _};
    use nodus_client_core::model::CustomEmoji;

    use super::{EmojiText, EmojiTextProps};

    fn render(text: &str, emojis: Vec<CustomEmoji>) -> String {
        Owner::new().with(|| {
            EmojiText(EmojiTextProps {
                text: text.to_owned(),
                emojis,
            })
            .to_html()
        })
    }

    #[test]
    fn an_emoji_token_becomes_an_image_and_the_text_stays_escaped() {
        let html = render(
            ":blob: <b>Alice</b>",
            vec![CustomEmoji {
                shortcode: "blob".to_owned(),
                url: "https://cdn.test/blob.png".to_owned(),
                static_url: None,
            }],
        );
        assert!(html.contains("src=\"https://cdn.test/blob.png\""), "{html}");
        assert!(html.contains("&lt;b&gt;Alice&lt;/b&gt;"), "{html}");
        assert!(!html.contains("<b>"), "{html}");
    }

    #[test]
    fn without_emojis_the_text_is_the_plain_node() {
        let html = render("Alice & Bob", Vec::new());
        assert!(html.contains("Alice &amp; Bob"), "{html}");
        assert!(!html.contains("<span"), "{html}");
        assert!(!html.contains("<img"), "{html}");
    }
}
