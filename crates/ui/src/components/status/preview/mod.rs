//! The compact link, account and status preview a status carries.
//!
//! A Mastodon card is a URL with a title, description and picture; Nodus cards add an
//! embedded account or a compact status under the same shape. Both paints draw one
//! component so the server's first paint and the hydrated client agree on the box, and the
//! external link always opens a new tab with a safe URL while the embedded account and
//! status link through the in-app handle paths in scope.
//!
//! Every field is optional on the wire: an empty card draws nothing, an unsafe URL is
//! dropped rather than rendered, and a missing nested object falls back to the ordinary
//! link card.

use leptos::prelude::*;
use nodus_client_core::model::{PreviewCard as CardData, PreviewCardKind};

mod account;
mod preview_status;

#[cfg(test)]
mod tests;

/// One status's preview card.
///
/// `kind` selects the richer account or status shape only when the nested object is present;
/// anything else draws the ordinary link card, so an older server and an unknown future kind
/// both stay readable.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn PreviewCard(
    /// The card the status carried.
    card: CardData,
) -> AnyView {
    match card.kind {
        PreviewCardKind::Account
            if card
                .account
                .as_ref()
                .is_some_and(|account| !account.acct.trim().is_empty()) =>
        {
            account::account_card(&card)
        }
        PreviewCardKind::Status
            if card
                .status
                .as_ref()
                .is_some_and(|preview| !preview.id.trim().is_empty()) =>
        {
            preview_status::status_card(&card)
        }
        _ => link_card(&card),
    }
}

/// The ordinary web card: a small thumbnail beside the title, description and provider.
fn link_card(card: &CardData) -> AnyView {
    let title = clean(&card.title);
    let description = clean(&card.description);
    let provider = clean(&card.provider_name).or_else(|| host_of_url(&card.url).map(str::to_owned));
    let image = card.image.as_deref().and_then(safe_remote_image);
    let favicon = card.favicon.as_deref().and_then(safe_remote_image);
    let href = safe_external(&card.url);
    if title.is_none()
        && description.is_none()
        && provider.is_none()
        && image.is_none()
        && favicon.is_none()
        && href.is_none()
    {
        return ().into_any();
    }
    let image_alt = card.image_description.clone().unwrap_or_default();
    let image_blurhash = card.blurhash.as_deref();
    let body = card_body(
        title,
        description,
        provider,
        favicon,
        image,
        image_alt,
        image_blurhash,
    );
    let kind = kind_label(card.kind);
    let content = if let Some(href) = href {
        view! {
            <a
                class="flex min-w-0 items-start gap-3 hover:underline"
                href=href
                target="_blank"
                rel="nofollow noopener noreferrer"
                data-card-link=""
            >
                {body}
            </a>
        }
        .into_any()
    } else {
        view! { <div class="flex min-w-0 items-start gap-3">{body}</div> }.into_any()
    };
    view! {
        <aside
            class="mt-2 min-w-0 overflow-hidden rounded-box border border-base-300 bg-base-200/50 p-3 transition-colors hover:border-primary/40"
            data-preview-card=""
            data-card-kind=kind
        >
            {content}
        </aside>
    }
    .into_any()
}

/// The text block shared by a linked and an unlinked card.
fn card_body(
    title: Option<String>,
    description: Option<String>,
    provider: Option<String>,
    favicon: Option<String>,
    image: Option<String>,
    image_alt: String,
    image_blurhash: Option<&str>,
) -> AnyView {
    let thumbnail = image.map(|src| {
        let placeholder = image_blurhash
            .map(crate::blurhash::placeholder_style)
            .filter(|style| !style.is_empty());
        let has_placeholder = placeholder.is_some();
        let on_load = move |event: leptos::ev::Event| {
            #[cfg(target_arch = "wasm32")]
            {
                use wasm_bindgen::JsCast as _;
                if !has_placeholder {
                    return;
                }
                if let Some(element) = event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                {
                    let _ = element.remove_attribute("style");
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (&event, has_placeholder);
            }
        };
        view! {
            <img
                class="h-16 w-16 shrink-0 rounded-box bg-base-300 object-cover"
                style=placeholder
                src=src
                alt=image_alt
                width="64"
                height="64"
                loading="lazy"
                decoding="async"
                referrerpolicy="no-referrer"
                on:load=on_load
            />
        }
    });
    let title = title.map(|title| {
        view! { <p class="line-clamp-2 text-sm leading-snug font-medium break-words">{title}</p> }
    });
    let description = description.map(|description| {
        view! { <p class="line-clamp-2 text-xs break-words opacity-70">{description}</p> }
    });
    let provider = provider.map(|provider| {
        let favicon = favicon.map(|src| {
            view! {
                <img
                    class="h-4 w-4 shrink-0 rounded-sm object-cover"
                    src=src
                    alt=""
                    width="16"
                    height="16"
                    loading="lazy"
                    decoding="async"
                    referrerpolicy="no-referrer"
                />
            }
        });
        view! {
            <p class="mt-1 flex min-w-0 items-center gap-1 text-xs opacity-60">
                {favicon}
                <span class="truncate">{provider}</span>
            </p>
        }
    });
    view! {
        {thumbnail}
        <div class="flex min-w-0 flex-1 flex-col gap-0.5">
            {title}
            {description}
            {provider}
        </div>
    }
    .into_any()
}

/// A trimmed non-empty field, as the card text.
pub(super) fn clean(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// The URL an external card link may open, when its scheme is safe.
pub(super) fn safe_external(url: &str) -> Option<String> {
    let trimmed = url.trim();
    crate::html::safe_url(trimmed).then(|| trimmed.to_owned())
}

/// The same-origin image URL for a card thumbnail or favicon, when its scheme is safe.
pub(super) fn safe_remote_image(url: &str) -> Option<String> {
    let trimmed = url.trim();
    (crate::html::safe_url(trimmed)).then(|| crate::picture::remote_image(trimmed))
}

fn host_of_url(url: &str) -> Option<&str> {
    let trimmed = url.trim();
    let (scheme, rest) = trimmed.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .trim();
    (!host.is_empty()).then_some(host)
}

fn kind_label(kind: PreviewCardKind) -> &'static str {
    match kind {
        PreviewCardKind::Link => "link",
        PreviewCardKind::Photo => "photo",
        PreviewCardKind::Video => "video",
        PreviewCardKind::Account => "account",
        PreviewCardKind::Status => "status",
        PreviewCardKind::Unknown => "unknown",
    }
}
