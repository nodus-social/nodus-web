//! The media rules both paints obey.
//!
//! A tile reserves its box before the file arrives, and a hidden attachment is veiled rather
//! than removed. Those two rules decide where the rest of a card sits, so they cannot be
//! re-derived per paint: the server would shift the page when the image landed, and the
//! client would shift it when the veil came off.

use nodus_client_core::model::{MediaAttachment, MediaKind, Status};

/// The box a tile reserves: published dimensions when the instance has them, 16:9 when it
/// does not.
///
/// `None` means "the wire carried no usable size", which is different from "1600×900": the
/// first is an aspect ratio the box keeps, the second is a `width`/`height` pair the browser
/// can use for layout before the file arrives.
#[must_use]
pub fn extent(attachment: &MediaAttachment) -> (Option<(u32, u32)>, String) {
    match (attachment.meta_width, attachment.meta_height) {
        (Some(width), Some(height)) if width > 0 && height > 0 => {
            (Some((width, height)), String::new())
        }
        _ => (None, "aspect-ratio: 16 / 9;".to_owned()),
    }
}

/// The inline style that reserves a tile's box.
#[must_use]
pub fn box_style(attachment: &MediaAttachment) -> String {
    let (pair, fallback) = extent(attachment);
    match pair {
        Some((width, height)) => format!("{fallback}aspect-ratio: {width} / {height};"),
        None => fallback,
    }
}

/// The inline style that sizes a veiled or framed media box identically to an unblurred
/// `<img>` capped by `max-h-[50rem]`.
///
/// Bounding `max-width` to `calc(50rem * width / height)` ensures tall portrait images
/// shrink horizontally in lockstep with the height cap, preventing layout shift and
/// box-shape mismatch when revealing sensitive content.
#[must_use]
pub fn frame_box_style(attachment: &MediaAttachment) -> String {
    match (attachment.meta_width, attachment.meta_height) {
        (Some(width), Some(height)) if width > 0 && height > 0 => {
            format!(
                "aspect-ratio: {width} / {height}; max-width: calc(50rem * {width} / {height});"
            )
        }
        _ => "aspect-ratio: 16 / 9;".to_owned(),
    }
}

/// The veil over a hidden attachment.
///
/// The scale is not decoration: a blur samples outside the element and would otherwise eat
/// its own edges, leaving a bright rim that shows the picture's outline.
#[must_use]
pub fn veil(blurred: bool) -> &'static str {
    if blurred {
        "filter: blur(18px); transform: scale(1.08);"
    } else {
        ""
    }
}

/// "Show 1 attachment" or "Show 3 attachments", worded once.
#[must_use]
pub fn attachments_label(status: &Status) -> String {
    match status.media_attachments.len() {
        1 => "Show 1 attachment".to_owned(),
        count => format!("Show {count} attachments"),
    }
}

/// Whether a status's media must stay behind the shared reveal gate.
///
/// Mastodon's status flag covers the whole set, and an attachment may also carry its own
/// flag. Either one gates the set: every surface then shows the same cover and, once the
/// reader reveals it, the same unblurred tiles.
#[must_use]
pub fn has_sensitive_media(status: &Status) -> bool {
    status.sensitive || status.media_attachments.iter().any(|media| media.sensitive)
}

/// Whether a status's media must stay behind the shared gallery-wide reveal gate.
///
/// Mastodon's status flag covers the whole set, and when every attachment in the set is
/// individually marked sensitive the whole gallery shares one reveal button. Mixed posts
/// (such as Misskey notes where only some files carry `isSensitive: true`) stay un-gated
/// at the gallery level so safe tiles render immediately and only sensitive tiles veil.
#[must_use]
pub fn gates_whole_gallery(status: &Status) -> bool {
    status.sensitive
        || (!status.media_attachments.is_empty()
            && status.media_attachments.iter().all(|media| media.sensitive))
}

/// Whether a player element (rather than an image) is the right tile for this kind.
#[must_use]
pub fn is_player(kind: MediaKind) -> bool {
    matches!(kind, MediaKind::Video | MediaKind::Gifv | MediaKind::Audio)
}

/// The inline style for a tile whose size may be unknown, which is what a Leptos view has
/// in hand before it has an attachment.
///
/// `auto <ratio>` reserves the ratio before the file arrives (preventing layout shift when
/// dimensions match) and lets the browser adopt the true intrinsic aspect ratio once loaded
/// (preventing cropping when dimensions are absent or mismatched). Matching
/// `max-width: calc(50rem * width / height)` keeps unblurred and blurred boxes identical
/// when capped by `max-h-[50rem]`.
#[must_use]
pub fn style_for(width: Option<u32>, height: Option<u32>) -> String {
    match (width, height) {
        (Some(width), Some(height)) if width > 0 && height > 0 => {
            format!(
                "aspect-ratio: auto {width} / {height}; max-width: calc(50rem * {width} / {height});"
            )
        }
        _ => "aspect-ratio: auto 16 / 9;".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attachment(width: Option<u32>, height: Option<u32>) -> MediaAttachment {
        MediaAttachment {
            id: "1".to_owned(),
            kind: MediaKind::Image,
            url: Some("https://example.test/a.png".to_owned()),
            preview_url: None,
            remote_url: None,
            description: None,
            blurhash: None,
            meta_width: width,
            meta_height: height,
            sensitive: false,
            processing_state: None,
            processing_progress: None,
        }
    }

    #[test]
    fn a_published_size_is_used_and_an_absent_one_falls_back_to_sixteen_by_nine() {
        assert_eq!(
            box_style(&attachment(Some(800), Some(600))),
            "aspect-ratio: 800 / 600;"
        );
        assert_eq!(box_style(&attachment(None, None)), "aspect-ratio: 16 / 9;");
        assert_eq!(
            box_style(&attachment(Some(0), Some(600))),
            "aspect-ratio: 16 / 9;"
        );
    }

    #[test]
    fn a_veiled_tile_scales_so_the_blur_has_no_rim() {
        assert!(veil(true).contains("scale(1.08)"));
        assert_eq!(veil(false), "");
    }

    #[test]
    fn frame_box_style_and_style_for_share_max_width_cap() {
        assert_eq!(
            frame_box_style(&attachment(Some(1078), Some(1500))),
            "aspect-ratio: 1078 / 1500; max-width: calc(50rem * 1078 / 1500);"
        );
        assert_eq!(
            style_for(Some(1078), Some(1500)),
            "aspect-ratio: auto 1078 / 1500; max-width: calc(50rem * 1078 / 1500);"
        );
        assert_eq!(
            frame_box_style(&attachment(None, None)),
            "aspect-ratio: 16 / 9;"
        );
        assert_eq!(style_for(None, None), "aspect-ratio: auto 16 / 9;");
    }

    #[test]
    fn gates_whole_gallery_only_when_status_or_all_attachments_are_sensitive() {
        use nodus_client_core::model::{Account, Visibility};

        let make_status = |sensitive: bool, items: Vec<MediaAttachment>| Status {
            id: "1".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            content: String::new(),
            visibility: Visibility::Public,
            account: Account {
                id: "1".to_owned(),
                acct: "alice@example.org".to_owned(),
                display_name: "Alice".to_owned(),
                note: String::new(),
                avatar: String::new(),
                avatar_meta: None,
                created_at: None,
                language: None,
                location: None,
                birthday: None,
                avatar_blurhash: None,
                banner_blurhash: None,
                header: String::new(),
                header_meta: None,
                bot: false,
                locked: false,
                followers_count: 0,
                following_count: 0,
                statuses_count: 0,
                last_status_at: None,
                discoverable: None,
                indexable: None,
                noindex: None,
                fields: Vec::new(),
                also_known_as: Vec::new(),
                moved_to: None,
                emojis: Vec::new(),
                roles: Vec::new(),
                avatar_decorations: Vec::new(),
                is_cat: false,
                online_status: None,
                followers_visibility: None,
                following_visibility: None,
            },
            favourites_count: 0,
            reblogs_count: 0,
            replies_count: 0,
            favourited: false,
            reblogged: false,
            bookmarked: false,
            reblog: None,
            quote: None,
            in_reply_to_id: None,
            group_id: None,
            emojis: Vec::new(),
            url: None,
            sensitive,
            spoiler_text: String::new(),
            language: None,
            content_format: None,
            content_source: None,
            media_attachments: items,
            mentions: Vec::new(),
            tags: Vec::new(),
            poll: None,
            edited_at: None,
            pinned: None,
            card: None,
            reactions: Vec::new(),
            viewer_reaction: None,
            place: None,
            event: None,
        };
        let mut sens = attachment(Some(100), Some(100));
        sens.sensitive = true;
        let safe = attachment(Some(100), Some(100));

        assert!(gates_whole_gallery(&make_status(
            true,
            vec![safe.clone(), sens.clone()]
        )));
        assert!(gates_whole_gallery(&make_status(
            false,
            vec![sens.clone(), sens.clone()]
        )));
        assert!(!gates_whole_gallery(&make_status(
            false,
            vec![safe.clone(), sens]
        )));
        assert!(!gates_whole_gallery(&make_status(false, vec![safe])));
        assert!(!gates_whole_gallery(&make_status(false, Vec::new())));
    }
}
