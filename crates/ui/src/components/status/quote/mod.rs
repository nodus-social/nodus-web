//! The quoted post inside a status: a compact card that links to the post it quotes.
//!
//! A quote is one level deep on the wire and this card draws only that level: it never
//! renders `quote.quote`, so a hostile or looping payload cannot recurse through the page.
//! The quoted content is sanitised and expanded with the quoted status's own emoji, and the
//! card links to the quoted post's in-app address, which a server paint renders as a working
//! anchor and the client's router follows.
//!
//! Media reuses the shared grid, so a quoted video or picture is the same tile it would be
//! on a status of its own; the server passes `interactive = false`, as it does for the body.

use leptos::prelude::*;
use nodus_client_core::model::Status;

use crate::media::{attachments_label, gates_whole_gallery};
use crate::media_grid::{GalleryMode, MediaGrid, MediaGridProps, Picture, SensitiveOverlay};
use crate::status_footer::{ReactionChips, ReactionChipsProps};

use super::preview::{PreviewCard, PreviewCardProps};

/// A quoted status, drawn compactly under the quoting status's body.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "a Leptos component receives its props by value; the quoted card owns one compact tree"
)]
pub fn QuoteCard(
    /// The quoted status. Its own quote, when it carries one, is deliberately not drawn.
    quote: Status,
    /// Opens the viewer on one picture; absent where nothing can be pressed.
    #[prop(optional_no_strip)]
    on_open_media: Option<Callback<(Vec<Picture>, usize)>>,
    /// Whether media offers a player or a gallery; false for the server paint.
    #[prop(default = true)]
    interactive: bool,
    /// Whether the reader already asked to see sensitive media.
    #[prop(default = false)]
    revealed_init: bool,
    /// Opens the quoted post inside the app when the card is pressed; absent on the server.
    #[prop(optional_no_strip)]
    on_open: Option<Callback<String>>,
) -> impl IntoView {
    let account = quote.account.clone();
    let name = crate::display_name(&account.display_name, &account.acct);
    let emojis = account.emojis.clone();
    let roles = account.roles.clone();
    let has_badges = roles
        .iter()
        .any(|role| role.badge && !role.name.trim().is_empty());
    let handle = crate::display_handle(&account.acct);
    let avatar = crate::picture::avatar(&account.avatar);
    let still = crate::picture::avatar_still(&account.avatar);
    let shape = crate::picture::avatar_box(account.avatar_shape());
    let decorations_below = account.avatar_decorations.clone();
    let decorations_above = decorations_below.clone();
    let is_cat = account.is_cat;
    let online_status = account.online_status.clone();
    let has_avatar = !avatar.is_empty();
    let href = crate::links::status_path(&account.acct, &quote.id, quote.url.as_deref());
    let open_path = StoredValue::new(href.clone());

    let content = quote.content.clone();
    let quote_emojis = quote.emojis.clone();
    let has_content = !content.trim().is_empty();
    let attachments = quote.media_attachments.clone();
    let has_media = !attachments.is_empty();
    let items = Signal::derive(move || attachments.clone());
    let gallery_sensitive = gates_whole_gallery(&quote);
    let veil_label = StoredValue::new(attachments_label(&quote));
    let quote_id = StoredValue::new(quote.id.clone());
    let (revealed, set_revealed) =
        signal(revealed_init || crate::sensitive::is_revealed(&quote.id));
    // A quoted status's own warning gates its media the same way a status body does,
    // with the same cover and the same saved preference.
    let hidden = move || gallery_sensitive && !revealed.get();
    let media_box = NodeRef::<leptos::html::Div>::new();
    let reveal_media = Callback::new(move |()| {
        crate::sensitive::reveal(&quote_id.get_value());
        set_revealed.set(true);
        super::body::focus_first_media(media_box);
    });
    let preview_card = quote.card.clone();
    let show_reactions = quote
        .reactions
        .iter()
        .any(|reaction| !reaction.reaction.trim().is_empty());
    let reaction_status = quote.clone();

    view! {
        <aside
            class="mt-2 rounded-box border border-base-300 bg-base-200/50 p-3 transition-colors hover:border-primary/40"
            data-quote=""
            on:click=move |event| {
                if from_control(&event) {
                    return;
                }
                let Some(on_open) = on_open else { return };
                #[cfg(target_arch = "wasm32")]
                {
                    event.prevent_default();
                    event.stop_propagation();
                }
                #[cfg(not(target_arch = "wasm32"))]
                let _ = &event;
                on_open.run(open_path.get_value());
            }
        >
            <div class="flex min-w-0 flex-col">
                <a
                    class="flex min-w-0 items-start gap-2 rounded-box hover:underline focus-visible:bg-primary/5 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
                    href=href
                    data-quote-author=""
                    on:click=move |event| {
                        let Some(on_open) = on_open else { return };
                        #[cfg(target_arch = "wasm32")]
                        {
                            event.prevent_default();
                            event.stop_propagation();
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        let _ = &event;
                        on_open.run(open_path.get_value());
                    }
                >
                    <span class="relative h-8 w-8 shrink-0 overflow-visible">
                        <crate::picture::CatEars is_cat=is_cat/>
                        <crate::picture::AvatarDecorations decorations=decorations_below below=true/>
                        <span class="relative z-0 block h-8 w-8 overflow-hidden rounded-full bg-base-300">
                            {has_avatar
                                .then(|| {
                                    view! {
                                        <crate::picture::Picture
                                            src=avatar
                                            still=still
                                            width=32
                                            height=32
                                            shape=shape
                                            class="size-8 rounded-full object-cover"
                                            alt=String::new()
                                        />
                                    }
                                })}
                        </span>
                        <crate::picture::AvatarDecorations decorations=decorations_above below=false/>
                        <crate::picture::OnlineIndicator status=online_status/>
                    </span>
                    <span class="min-w-0 flex-1">
                        <span class="block truncate text-sm font-semibold">
                            <crate::EmojiText text=name emojis=emojis/>
                        </span>
                        <span class="block truncate text-xs opacity-60">{handle}</span>
                    </span>
                </a>
                {has_badges
                    .then(|| {
                        view! {
                            <span class="mt-1 flex flex-wrap items-center gap-1 pl-10">
                                {crate::components::account_roles::RoleChips(
                                    crate::components::account_roles::RoleChipsProps {
                                        roles,
                                        badges_only: true,
                                        limit: 2,
                                        chip_class: "badge badge-outline badge-xs gap-1",
                                    },
                                )}
                            </span>
                        }
                    })}
            </div>
            {has_content
                .then(|| {
                    view! {
                        <div class="mt-2">
                            <super::body::translate::TranslatableBio
                                raw=content
                                emojis=quote_emojis
                            />
                        </div>
                    }
                })}
            {has_media
                .then(|| {
                    view! {
                        <div class="mt-2" node_ref=media_box>
                            <div class="relative overflow-hidden rounded-box">
                                {MediaGrid(MediaGridProps {
                                    items,
                                    hidden: Signal::derive(hidden),
                                    interactive,
                                    on_open: on_open_media,
                                    revealed: Signal::derive(move || revealed.get()),
                                    gallery: GalleryMode::Compact,
                                })}
                                <Show when=hidden>
                                    <SensitiveOverlay
                                        label=veil_label.get_value()
                                        on_reveal=reveal_media
                                    />
                                </Show>
                            </div>
                        </div>
                    }
                })}
            {preview_card.map(|card| PreviewCard(PreviewCardProps { card }))}
            {show_reactions.then(|| ReactionChips(ReactionChipsProps { status: reaction_status }))}
        </aside>
    }
}

/// Whether a press landed on something that owns its own click.
///
/// The quote card opens the quoted post from anywhere on it, except over a link, a button
/// or a player inside the quoted content: those already have a destination of their own.
fn from_control(event: &leptos::ev::MouseEvent) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast as _;

        event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| {
                element
                    .closest("a, button, input, textarea, select, summary, video, audio")
                    .ok()
                    .flatten()
            })
            .is_some()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = event;
        false
    }
}

#[cfg(test)]
mod tests;
