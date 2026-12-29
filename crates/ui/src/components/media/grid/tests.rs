//! The shared media grid's painted contract: cap, overflow badge, gallery list and veil.

use leptos::prelude::{Callback, Owner, RenderHtml as _, Signal};
use nodus_client_core::model::{MediaAttachment, MediaKind};

use super::{GalleryMode, MediaGrid, MediaGridProps, gallery_for, pictures};

fn attachment(id: &str, kind: MediaKind, sensitive: bool) -> MediaAttachment {
    MediaAttachment {
        id: id.to_owned(),
        kind,
        url: Some(format!("https://files.test/{id}.bin")),
        preview_url: Some(format!("https://files.test/{id}-preview.bin")),
        description: Some(format!("attachment {id}")),
        blurhash: None,
        meta_width: Some(640),
        meta_height: Some(480),
        sensitive,
        processing_state: None,
        processing_progress: None,
    }
}

const BLURHASH: &str = "LEHV6nWB2yk8pyo0adR*.7kCMdnj";

fn with_blurhash(mut media: MediaAttachment) -> MediaAttachment {
    media.blurhash = Some(BLURHASH.to_owned());
    media
}

fn images(count: usize) -> Vec<MediaAttachment> {
    (0..count)
        .map(|index| attachment(&format!("{index}"), MediaKind::Image, false))
        .collect()
}

fn render(items: Vec<MediaAttachment>, hidden: bool, interactive: bool, revealed: bool) -> String {
    render_with_gallery(items, hidden, interactive, revealed, GalleryMode::Compact)
}

fn render_with_gallery(
    items: Vec<MediaAttachment>,
    hidden: bool,
    interactive: bool,
    revealed: bool,
    gallery: GalleryMode,
) -> String {
    Owner::new().with(|| {
        MediaGrid(MediaGridProps {
            items: Signal::derive(move || items.clone()),
            hidden: Signal::stored(hidden),
            interactive,
            on_open: Some(Callback::new(move |_| ())),
            revealed: Signal::stored(revealed),
            gallery,
        })
        .to_html()
    })
}

fn tile_count(html: &str) -> usize {
    html.matches("<li class=\"relative self-start").count()
}

#[test]
fn one_to_four_attachments_paint_every_tile_without_an_overflow_badge() {
    for count in 1..=4 {
        let html = render(images(count), false, false, false);
        assert_eq!(tile_count(&html), count, "{count}: {html}");
        assert!(!html.contains("more attachments"), "{count}: {html}");
        assert!(!html.contains("+1"), "{count}: {html}");
    }
}

#[test]
fn more_than_four_attachments_paint_four_tiles_and_the_hidden_count() {
    let html = render(images(10), false, false, false);
    assert_eq!(tile_count(&html), 4, "{html}");
    assert!(html.contains("+6"), "{html}");
    assert!(html.contains("6 more attachments"), "{html}");
}

#[test]
fn mixed_attachments_count_towards_the_overflow_total() {
    let mut items = images(2);
    items.push(attachment("v", MediaKind::Video, false));
    items.push(attachment("a", MediaKind::Audio, false));
    items.push(attachment("g", MediaKind::Gifv, false));
    items.push(attachment("u", MediaKind::Unknown, false));
    items.push(attachment("i", MediaKind::Image, false));

    let html = render(items, false, false, false);
    assert_eq!(tile_count(&html), 4, "{html}");
    assert!(html.contains("+3"), "seven attachments hide three: {html}");
    assert!(html.contains("3 more attachments"), "{html}");
}

#[test]
fn an_interactive_overflow_tile_offers_an_accessible_gallery_button() {
    let mut items = images(3);
    items.push(attachment("v", MediaKind::Video, false));
    items.push(attachment("hidden", MediaKind::Image, false));
    items.push(attachment("hidden2", MediaKind::Image, false));

    let html = render(items, false, true, false);
    assert_eq!(tile_count(&html), 4, "{html}");
    assert!(html.contains("+2"), "{html}");
    assert!(
        html.contains("aria-label=\"Open gallery, 2 more attachments\""),
        "{html}"
    );
}

#[test]
fn the_gallery_keeps_every_picture_and_opens_on_the_pressed_attachment() {
    let mut items = images(3);
    items.push(attachment("hidden", MediaKind::Image, false));
    items.push(attachment("fifth", MediaKind::Image, false));

    assert_eq!(pictures(&items).len(), 5);
    let (all, position) = gallery_for(&items, "hidden");
    assert_eq!(all.len(), 5, "the viewer receives pictures beyond the cap");
    assert_eq!(all[position].url, "https://files.test/hidden.bin");

    let mut mixed = images(2);
    mixed.push(attachment("video", MediaKind::Video, false));
    mixed.push(attachment("hidden-image", MediaKind::Image, false));
    let (all, position) = gallery_for(&mixed, "video");
    assert_eq!(all.len(), 3);
    assert_eq!(all[position].url, "https://files.test/hidden-image.bin");
}

#[test]
fn hidden_media_is_veiled_and_a_revealed_attachment_stops_blurring() {
    let flagged = vec![attachment("m1", MediaKind::Image, true)];
    let hidden = render(flagged.clone(), true, false, false);
    assert!(hidden.contains("filter: blur(18px)"), "{hidden}");
    assert!(hidden.contains("aria-hidden=\"true\""), "{hidden}");

    let unrevealed = render(flagged.clone(), false, false, false);
    assert!(unrevealed.contains("filter: blur(18px)"), "{unrevealed}");

    let revealed = render(flagged, false, false, true);
    assert!(!revealed.contains("filter: blur(18px)"), "{revealed}");
}

#[test]
fn blurhash_placeholders_paint_for_image_and_video_tiles() {
    let image = with_blurhash(attachment("image", MediaKind::Image, false));
    let video = with_blurhash(attachment("video", MediaKind::Video, false));
    let gifv = with_blurhash(attachment("gifv", MediaKind::Gifv, false));

    let html = render(vec![image, video.clone(), gifv], false, true, false);
    assert_eq!(
        html.matches("background-image: url(").count(),
        3,
        "image and both video poster tiles carry a blurhash: {html}"
    );
    assert_eq!(
        html.matches("background-size: 100% 100%").count(),
        3,
        "{html}"
    );
    assert!(html.contains("data:image/png;base64,"), "{html}");

    let passive = render(vec![video], false, false, false);
    assert_eq!(
        passive.matches("background-image: url(").count(),
        1,
        "a passive video tile keeps the blurhash behind its poster: {passive}"
    );

    let single_image = render(
        vec![with_blurhash(attachment("single", MediaKind::Image, false))],
        false,
        false,
        false,
    );
    let img_start = single_image.find("<img").expect("img tag");
    assert!(
        !single_image[..img_start].contains("background-image: url("),
        "unblurred image blurhash lives on the img, not the wrapper: {single_image}"
    );
    assert!(
        single_image[img_start..].contains("background-image: url("),
        "unblurred image paints its blurhash on the img element: {single_image}"
    );
}

#[test]
fn hidden_media_paints_blurhash_placeholders_without_loading_image_previews() {
    let image = with_blurhash(attachment("m1", MediaKind::Image, true));
    let video = with_blurhash(attachment("v1", MediaKind::Video, true));

    let html = render(vec![image.clone(), video], true, false, false);
    assert!(html.contains("filter: blur(18px)"), "{html}");
    assert_eq!(
        html.matches("background-image: url(").count(),
        2,
        "hidden image and video tiles both keep their blurhash: {html}"
    );
    assert!(
        !html.contains("https://files.test/m1-preview.bin"),
        "a hidden image tile must not fetch its preview before reveal: {html}"
    );
    assert!(
        !html.contains("https://files.test/m1.bin"),
        "a hidden image tile must not fetch its original before reveal: {html}"
    );
    assert!(
        !html.contains("v1-preview.bin"),
        "a hidden video tile must not fetch its poster before reveal: {html}"
    );
    assert!(
        !html.contains("https://files.test/v1.bin"),
        "a hidden video tile must not fetch its video before reveal: {html}"
    );

    let unrevealed = render(vec![image], false, false, false);
    assert!(unrevealed.contains("filter: blur(18px)"), "{unrevealed}");
    assert_eq!(
        unrevealed.matches("background-image: url(").count(),
        1,
        "{unrevealed}"
    );
    assert!(
        !unrevealed.contains("https://files.test/m1-preview.bin"),
        "an unrevealed sensitive image must not fetch its preview: {unrevealed}"
    );

    let revealed = render(
        vec![with_blurhash(attachment("m1", MediaKind::Image, true))],
        false,
        false,
        true,
    );
    assert!(
        revealed.contains("src=\"https://files.test/m1-preview.bin\""),
        "{revealed}"
    );
    assert!(!revealed.contains("filter: blur(18px)"), "{revealed}");
    assert_eq!(
        revealed.matches("background-image: url(").count(),
        1,
        "the revealed image keeps the blurhash behind its preview: {revealed}"
    );
}

#[test]
fn a_full_gallery_paints_every_attachment_without_an_overflow_badge() {
    let html = render_with_gallery(images(7), false, false, false, GalleryMode::Full);
    assert_eq!(tile_count(&html), 7, "{html}");
    assert!(!html.contains("more attachments"), "{html}");
    assert!(!html.contains("+3"), "{html}");
}

#[test]
fn an_image_without_dimensions_reserves_sixteen_by_nine() {
    let mut item = attachment("unknown", MediaKind::Image, false);
    item.meta_width = None;
    item.meta_height = None;
    let html = render(vec![item], false, false, false);
    assert!(
        html.contains(r#"<div class="relative w-full overflow-hidden rounded-box bg-base-300""#),
        "{html}"
    );
    assert!(
        !html.contains(r#"<div class="relative max-h-[50rem]"#),
        "{html}"
    );
    assert!(
        html.contains(r#"class="mx-auto block h-auto max-h-[50rem] w-full object-contain""#),
        "{html}"
    );
    assert!(html.contains("aspect-ratio: auto 16 / 9;"), "{html}");
    assert!(!html.contains(r#"width="""#), "{html}");
    assert!(!html.contains(r#"height="""#), "{html}");
}

#[test]
fn an_image_with_dimensions_sets_auto_ratio_and_size_on_the_img() {
    let mut item = attachment("portrait", MediaKind::Image, false);
    item.meta_width = Some(752);
    item.meta_height = Some(1062);
    let html = render(vec![item], false, false, false);
    assert!(html.contains("aspect-ratio: auto 752 / 1062;"), "{html}");
    assert!(html.contains(r#"width="752""#), "{html}");
    assert!(html.contains(r#"height="1062""#), "{html}");
    assert!(
        html.contains(r#"class="mx-auto block h-auto max-h-[50rem] w-full object-contain""#),
        "{html}"
    );
    let wrapper_end = html.find("<img").expect("img tag");
    let wrapper = &html[..wrapper_end];
    assert!(!wrapper.contains("aspect-ratio:"), "{wrapper}");
    assert!(!wrapper.contains("max-h-[50rem]"), "{wrapper}");
}

#[test]
fn blurred_and_unblurred_tiles_share_identical_frame_geometry() {
    let mut sensitive = attachment("portrait-sens", MediaKind::Image, true);
    sensitive.meta_width = Some(1078);
    sensitive.meta_height = Some(1500);

    let blurred_html = render(vec![sensitive.clone()], true, true, false);
    assert!(
        blurred_html.contains("aspect-ratio: 1078 / 1500; max-width: calc(50rem * 1078 / 1500);"),
        "{blurred_html}"
    );
    assert!(
        blurred_html.contains("mx-auto max-h-[50rem] w-full overflow-hidden"),
        "{blurred_html}"
    );
    assert!(
        !blurred_html.contains("<button"),
        "blurred tile must stay non-interactive behind the veil: {blurred_html}"
    );

    let revealed_html = render(vec![sensitive], false, true, true);
    assert!(
        revealed_html
            .contains("aspect-ratio: auto 1078 / 1500; max-width: calc(50rem * 1078 / 1500);"),
        "{revealed_html}"
    );
    assert!(revealed_html.contains("max-h-[50rem]"), "{revealed_html}");
}

#[test]
fn mixed_sensitivity_tiles_veil_only_sensitive_items_with_per_tile_overlay() {
    let safe = attachment("safe-img", MediaKind::Image, false);
    let nsfw = with_blurhash(attachment("nsfw-img", MediaKind::Image, true));
    let html = render(vec![safe, nsfw], false, true, false);

    assert!(
        html.contains("src=\"https://files.test/safe-img-preview.bin\""),
        "safe tile renders immediately: {html}"
    );
    assert!(
        !html.contains("nsfw-img-preview.bin"),
        "sensitive tile must not fetch its preview before reveal: {html}"
    );
    assert_eq!(html.matches("filter: blur(18px)").count(), 1, "{html}");
    assert_eq!(html.matches("Sensitive content").count(), 1, "{html}");
    assert_eq!(html.matches("Show attachment").count(), 1, "{html}");
}
