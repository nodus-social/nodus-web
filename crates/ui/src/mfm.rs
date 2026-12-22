//! A deliberately small MFM renderer.
//!
//! Misskey sends note text as MFM; Mastodon-shaped clients receive HTML. The
//! shared body renders the former only when the status says its source is MFM.
//! This is not a full MFM implementation: it covers the formatting and the
//! animation functions the timeline uses, escapes every text and attribute, and
//! leaves unknown functions visible as their content rather than dropping it.

use nodus_client_core::model::CustomEmoji;

/// Deepest nesting the renderer recurses into. Note text arrives over federation
/// from anyone, so past this cap the rest of the text is escaped and kept
/// inert: a note nested thousands deep must not exhaust the stack of the SSR
/// process or trap the WASM client.
const MAX_DEPTH: usize = 32;

/// Renders MFM to HTML, substituting the status's custom emoji.
#[must_use]
pub fn render(source: &str, emojis: &[CustomEmoji]) -> String {
    crate::html::with_emojis(&inline(source, 0), emojis)
}

fn inline(source: &str, depth: usize) -> String {
    if depth >= MAX_DEPTH {
        return escape(source);
    }
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while !rest.is_empty() {
        if let Some((body, after)) = delimited(rest, "**", "**") {
            out.push_str("<strong>");
            out.push_str(&inline(body, depth + 1));
            out.push_str("</strong>");
            rest = after;
        } else if let Some((body, after)) = delimited(rest, "~~", "~~") {
            out.push_str("<del>");
            out.push_str(&inline(body, depth + 1));
            out.push_str("</del>");
            rest = after;
        } else if let Some((body, after)) = delimited(rest, "*", "*") {
            out.push_str("<em>");
            out.push_str(&inline(body, depth + 1));
            out.push_str("</em>");
            rest = after;
        } else if let Some((body, after)) = delimited(rest, "`", "`") {
            out.push_str("<code>");
            out.push_str(&escape(body));
            out.push_str("</code>");
            rest = after;
        } else if let Some(after) = rest.strip_prefix("$[") {
            if let Some((body, after)) = bracket(after) {
                out.push_str(&function(body, depth + 1));
                rest = after;
            } else {
                out.push_str("$[");
                rest = after;
            }
        } else {
            let character = rest.chars().next().expect("non-empty");
            match character {
                '\n' => out.push_str("<br>"),
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&#39;"),
                _ => out.push(character),
            }
            rest = &rest[character.len_utf8()..];
        }
    }
    out
}

/// Returns the body and the remainder when `source` starts with `open` and has
/// a matching `close` later. An empty body is accepted but an empty delimiter
/// pair is not, so `**` alone stays literal.
fn delimited<'a>(source: &'a str, open: &str, close: &str) -> Option<(&'a str, &'a str)> {
    let after_open = source.strip_prefix(open)?;
    let end = after_open.find(close)?;
    if end == 0 {
        return None;
    }
    Some((&after_open[..end], &after_open[end + close.len()..]))
}

/// Finds the closing `]` of a function body, respecting nested brackets.
fn bracket(source: &str) -> Option<(&str, &str)> {
    let mut depth = 0_usize;
    for (index, character) in source.char_indices() {
        match character {
            '[' => depth += 1,
            ']' if depth == 0 => return Some((&source[..index], &source[index + 1..])),
            ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

/// Renders one function call. `depth` is the nesting depth of its content, one
/// below the level [`inline`] reached the `$[` at.
fn function(body: &str, depth: usize) -> String {
    let (head, content) = body.split_once(' ').unwrap_or((body, ""));
    let (name, argument) = head
        .split_once('.')
        .map_or((head, None), |(name, argument)| (name, Some(argument)));
    match name {
        "x2" | "x3" | "x4" | "spin" | "shake" | "jelly" | "tada" | "jump" | "bounce"
        | "rainbow" | "sparkle" | "blur" => {
            format!(
                "<span class=\"mfm-{name}\">{}</span>",
                inline(content, depth)
            )
        }
        "font"
            if matches!(
                argument,
                Some("serif" | "sans" | "monospace" | "cursive" | "fantasy")
            ) =>
        {
            format!(
                "<span class=\"mfm-font\" style=\"font-family:{}\">{}</span>",
                argument.unwrap_or_default(),
                inline(content, depth)
            )
        }
        "fg" | "bg" if argument.is_some_and(safe_color) => {
            let property = if name == "fg" {
                "color"
            } else {
                "background-color"
            };
            format!(
                "<span style=\"{property}:{}\">{}</span>",
                argument.unwrap_or_default(),
                inline(content, depth)
            )
        }
        _ => inline(content, depth),
    }
}

fn safe_color(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'#' | b'%'))
}

fn escape(text: &str) -> String {
    crate::html::escape(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_escaped_before_markup_is_added() {
        assert_eq!(inline("<script>&", 0), "&lt;script&gt;&amp;");
    }

    #[test]
    fn emphasis_and_code_are_rendered() {
        assert_eq!(
            inline("**bold** *italic* ~~gone~~ `x<y`", 0),
            "<strong>bold</strong> <em>italic</em> <del>gone</del> <code>x&lt;y</code>"
        );
    }

    #[test]
    fn animation_functions_wrap_their_content() {
        assert_eq!(
            inline("$[spin hello]", 0),
            "<span class=\"mfm-spin\">hello</span>"
        );
    }

    #[test]
    fn unknown_functions_keep_their_content() {
        assert_eq!(inline("$[unknown hello]", 0), "hello");
    }

    #[test]
    fn unsafe_colours_are_ignored() {
        assert_eq!(inline("$[fg.red;x hello]", 0), "hello");
    }

    #[test]
    fn nesting_below_the_cap_renders_every_level() {
        let source = format!("{}x{}", "$[spin ".repeat(3), "]".repeat(3));
        assert_eq!(
            render(&source, &[]),
            format!(
                "{}x{}",
                "<span class=\"mfm-spin\">".repeat(3),
                "</span>".repeat(3)
            )
        );
    }

    #[test]
    fn deeply_nested_functions_stop_at_the_depth_cap() {
        let source = format!("{}x{}", "$[spin ".repeat(5_000), "]".repeat(5_000));
        let html = render(&source, &[]);
        assert_eq!(
            html.matches("<span class=\"mfm-spin\">").count(),
            MAX_DEPTH,
            "only the cap's worth of levels is markup"
        );
        assert_eq!(html.matches("</span>").count(), MAX_DEPTH);
        // Past the cap the note is inert text, not nested markup.
        assert!(html.contains("$[spin $[spin"), "html was {html}");
    }

    #[test]
    fn custom_emoji_are_painted_once() {
        let emoji = CustomEmoji {
            shortcode: "wave".to_owned(),
            url: "https://cdn.test/wave.png".to_owned(),
            static_url: None,
        };
        let html = render("hi :wave:", &[emoji]);
        assert_eq!(
            html.matches("src=\"https://cdn.test/wave.png\"").count(),
            1,
            "html was {html}"
        );
    }

    #[test]
    fn custom_emoji_rejects_unsafe_url() {
        let emoji = CustomEmoji {
            shortcode: "evil".to_owned(),
            url: "javascript:alert(1)".to_owned(),
            static_url: None,
        };
        let html = render("hi :evil:", &[emoji]);
        assert!(!html.contains("<img"), "html was {html}");
        assert!(!html.contains("javascript:"), "html was {html}");
    }

    #[test]
    fn custom_emoji_does_not_chain_replace_across_urls() {
        let emojis = [
            CustomEmoji {
                shortcode: "a".to_owned(),
                url: "https://cdn.test/:b:.png".to_owned(),
                static_url: None,
            },
            CustomEmoji {
                shortcode: "b".to_owned(),
                url: "https://evil.test/b.png".to_owned(),
                static_url: None,
            },
        ];
        let html = render(":a:", &emojis);
        assert!(html.contains("src=\"https://cdn.test/:b:.png\""), "{html}");
        assert!(!html.contains("evil.test"), "{html}");
    }

    #[test]
    fn custom_emoji_does_not_expand_inside_attributes() {
        let emoji = CustomEmoji {
            shortcode: "red".to_owned(),
            url: "https://cdn.test/red.png".to_owned(),
            static_url: None,
        };
        let html = render("$[fg.red :red:]", &[emoji]);
        assert!(html.contains("style=\"color:red\""), "{html}");
        assert_eq!(
            html.matches("src=\"https://cdn.test/red.png\"").count(),
            1,
            "{html}"
        );
    }
}
