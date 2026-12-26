//! Canonical custom-emoji shortcodes shared by every picker and reaction key.
//!
//! Nodus names a custom emoji with the server that hosts it: `:name@host:` is the wire
//! standard for reaction keys and declared emoji lists, while a bare shortcode is a legacy
//! or local spelling. One rule here keeps the reaction picker, the composer catalogue and
//! the fallback palette offering the same token.

use nodus_client_core::model::CustomEmoji;

/// A shortcode qualified with `host` unless it already names a server.
///
/// An empty host leaves the shortcode as it arrived: there is nothing truthful to append.
#[must_use]
pub fn qualified_shortcode(shortcode: &str, host: &str) -> String {
    let shortcode = shortcode.trim();
    if shortcode.is_empty() || shortcode.contains('@') {
        return shortcode.to_owned();
    }
    let host = host.trim();
    if host.is_empty() {
        shortcode.to_owned()
    } else {
        format!("{shortcode}@{host}")
    }
}

/// One emoji with its canonical shortcode; the picture fields stay untouched.
#[must_use]
pub fn qualified_emoji(emoji: &CustomEmoji, host: &str) -> CustomEmoji {
    CustomEmoji {
        shortcode: qualified_shortcode(&emoji.shortcode, host),
        ..emoji.clone()
    }
}

/// A catalogue whose shortcodes are host-qualified, with duplicate tokens collapsed.
///
/// The first entry for a shortcode wins, so a status's own declaration is not replaced by a
/// later copy of the same picture.
#[must_use]
pub fn qualified_catalogue(emojis: &[CustomEmoji], host: &str) -> Vec<CustomEmoji> {
    let mut out: Vec<CustomEmoji> = Vec::new();
    for emoji in emojis {
        let qualified = qualified_emoji(emoji, host);
        if qualified.shortcode.is_empty()
            || out
                .iter()
                .any(|known| known.shortcode == qualified.shortcode)
        {
            continue;
        }
        out.push(qualified);
    }
    out
}

/// Concatenates two catalogues, keeping the first entry for each shortcode.
#[must_use]
pub fn merge_catalogues(base: &[CustomEmoji], extra: &[CustomEmoji]) -> Vec<CustomEmoji> {
    let mut out: Vec<CustomEmoji> = Vec::new();
    for emoji in base.iter().chain(extra) {
        if emoji.shortcode.is_empty() || out.iter().any(|known| known.shortcode == emoji.shortcode)
        {
            continue;
        }
        out.push(emoji.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use nodus_client_core::model::CustomEmoji;

    use super::{merge_catalogues, qualified_catalogue, qualified_shortcode};

    fn emoji(shortcode: &str, url: &str) -> CustomEmoji {
        CustomEmoji {
            shortcode: shortcode.to_owned(),
            url: url.to_owned(),
            static_url: None,
        }
    }

    #[test]
    fn a_bare_shortcode_is_qualified_once_with_its_host() {
        assert_eq!(
            qualified_shortcode("blob", "social.test"),
            "blob@social.test"
        );
        assert_eq!(
            qualified_shortcode("blob@other.test", "social.test"),
            "blob@other.test"
        );
        assert_eq!(
            qualified_shortcode(" blob ", "social.test"),
            "blob@social.test"
        );
        assert_eq!(qualified_shortcode("blob", " "), "blob");
        assert_eq!(qualified_shortcode("", "social.test"), "");
    }

    #[test]
    fn a_qualified_catalogue_keeps_the_first_entry_for_a_token() {
        let catalogue = qualified_catalogue(
            &[
                emoji("blob", "https://cdn.test/first.png"),
                emoji("blob@social.test", "https://cdn.test/second.png"),
                emoji("wave", "https://cdn.test/wave.png"),
            ],
            "social.test",
        );
        assert_eq!(catalogue.len(), 2);
        assert_eq!(catalogue[0].shortcode, "blob@social.test");
        assert_eq!(catalogue[0].url, "https://cdn.test/first.png");
        assert_eq!(catalogue[1].shortcode, "wave@social.test");
    }

    #[test]
    fn merging_catalogues_prefers_the_existing_entry() {
        let existing = [emoji("blob@social.test", "https://cdn.test/first.png")];
        let extra = [
            emoji("blob@social.test", "https://cdn.test/second.png"),
            emoji("wave@social.test", "https://cdn.test/wave.png"),
        ];
        let merged = merge_catalogues(&existing, &extra);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].url, "https://cdn.test/first.png");
        assert_eq!(merged[1].shortcode, "wave@social.test");
    }
}
