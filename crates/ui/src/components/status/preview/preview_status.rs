//! The compact status preview embedded in a `kind = status` preview.
//!
//! The preview is one level deep by construction: [`PreviewStatus`] carries no nested card,
//! so it cannot recurse. A sensitive preview never paints content even if a hostile payload
//! includes it anyway; it shows the content warning in its place.

use leptos::prelude::*;
use nodus_client_core::model::{CustomEmoji, PreviewCard as CardData, PreviewStatus};

/// A compact status: author, timestamp, snippet or warning, linking to the thread.
#[expect(
    clippy::too_many_lines,
    reason = "one compact preview: header, body and footer are one tree"
)]
pub(super) fn status_card(card: &CardData) -> AnyView {
    let Some(preview) = card.status.as_ref() else {
        return ().into_any();
    };
    let account = &preview.account;
    let href = crate::links::status_path(
        &account.acct,
        &preview.id,
        (!preview.url.trim().is_empty()).then_some(preview.url.as_str()),
    );
    let name = crate::display_name(&account.display_name, &account.acct);
    let mut emojis = account.emojis.clone();
    emojis.extend(preview.emojis.clone());
    let handle = crate::display_handle(&account.acct);
    let avatar_src = super::safe_remote_image(&account.avatar);
    let still = avatar_src
        .as_ref()
        .and_then(|_| crate::picture::avatar_still(&account.avatar));
    let shape = crate::picture::avatar_box(account.avatar_shape());
    let avatar = avatar_src.map_or_else(
        || view! { <span class="size-8 shrink-0 rounded-full bg-base-300"></span> }.into_any(),
        |src| {
            view! {
                <crate::picture::Picture
                    src=src
                    still=still
                    width=32
                    height=32
                    shape=shape
                    class="size-8 shrink-0 rounded-full bg-base-300 object-cover"
                    alt=String::new()
                />
            }
            .into_any()
        },
    );
    let timestamp = super::clean(&preview.created_at).map(|created_at| {
        let label = date_label(&created_at);
        view! {
            <time class="shrink-0 text-xs whitespace-nowrap opacity-50" datetime=created_at>
                {label}
            </time>
        }
    });
    let body = status_body(preview, &emojis);
    let media = if preview.sensitive {
        ().into_any()
    } else {
        let items: Vec<AnyView> = preview
            .media_attachments
            .iter()
            .filter_map(|media| {
                let src = super::safe_remote_image(&media.preview_url)
                    .or_else(|| super::safe_remote_image(&media.url))?;
                let alt = media.description.clone().unwrap_or_default();
                Some(
                    view! {
                        <a class="block min-w-0 overflow-hidden rounded-box bg-base-300" href=href.clone()>
                            <img
                                class="h-20 w-full object-cover"
                                src=src
                                alt=alt
                                loading="lazy"
                                decoding="async"
                                referrerpolicy="no-referrer"
                                data-card-media=""
                            />
                        </a>
                    }
                    .into_any(),
                )
            })
            .collect();
        if items.is_empty() {
            ().into_any()
        } else {
            let columns = if items.len() == 1 {
                "grid-cols-1"
            } else {
                "grid-cols-2"
            };
            view! {
                <div class=format!("mt-2 grid {columns} gap-1") data-card-media-grid="">
                    {items}
                </div>
            }
            .into_any()
        }
    };

    view! {
        <aside
            class="mt-2 min-w-0 overflow-hidden rounded-box border border-base-300 bg-base-200/50 p-3 transition-colors hover:border-primary/40"
            data-preview-card=""
            data-card-kind="status"
        >
            <a class="flex min-w-0 items-center gap-2 hover:underline" href=href data-card-status="">
                {avatar}
                <span class="min-w-0 flex-1">
                    <span class="block truncate text-sm font-semibold">
                        <crate::EmojiText text=name emojis=emojis/>
                    </span>
                    <span class="block truncate text-xs opacity-60">{handle}</span>
                </span>
                {timestamp}
            </a>
            {body}
            {media}
        </aside>
    }
    .into_any()
}

/// The warning or snippet under the preview's author line.
fn status_body(preview: &PreviewStatus, emojis: &[CustomEmoji]) -> AnyView {
    if preview.sensitive {
        let warning = if preview.spoiler_text.trim().is_empty() {
            "Sensitive content".to_owned()
        } else {
            format!("Sensitive content: {}", preview.spoiler_text.trim())
        };
        let warning_html = crate::html::text_with_emojis(&warning, emojis);
        return view! {
            <p
                class="mt-2 rounded-box bg-base-200 px-2 py-1 text-xs"
                data-card-spoiler=""
                inner_html=warning_html
            ></p>
        }
        .into_any();
    }
    if let Some(text) = preview
        .content_text
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return view! {
            <p class="line-clamp-3 mt-2 text-sm break-words whitespace-pre-line" data-card-snippet="">
                <crate::EmojiText text=text.to_owned() emojis=emojis.to_vec()/>
            </p>
        }
        .into_any();
    }
    if let Some(content) = preview
        .content
        .as_deref()
        .map(str::trim)
        .filter(|content| !content.is_empty())
    {
        let links = crate::links::hosts();
        let html = crate::html::prepared_with_hosts(content, emojis, &links);
        return view! {
            <div class="nodus-status-body line-clamp-3 mt-2 text-sm break-words" data-card-snippet="">
                <span inner_html=html></span>
            </div>
        }
        .into_any();
    }
    ().into_any()
}

/// The date part of an RFC 3339 stamp, or the stamp itself when it has no date prefix.
fn date_label(created_at: &str) -> String {
    let trimmed = created_at.trim();
    trimmed
        .get(..10)
        .filter(|date| {
            date.as_bytes().get(4) == Some(&b'-') && date.as_bytes().get(7) == Some(&b'-')
        })
        .map_or_else(|| trimmed.to_owned(), str::to_owned)
}
