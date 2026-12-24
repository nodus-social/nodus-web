//! One recommended post.
//!
//! The body and the age arrive already prepared: the body because the server has the
//! instance's HTML and the client has to strip it, and the age because a clock is not
//! state this crate may read (the same reason `PageHeader` takes its counters).

use leptos::prelude::*;
use nodus_client_core::model::{
    Account, CustomEmoji, MediaAttachment, MediaKind, Status, Visibility,
};
use nodus_shared::{PostEmoji, PostItem, PostMedia};

use crate::media_grid::Picture;
use crate::status_card::StatusCard;

/// A post card: who wrote it, what it says, and where to read the original.
///
/// `on_seen` and `on_left` are how the caller records an impression (written when the
/// card leaves the screen, so it can carry dwell). The server passes neither and the
/// card renders identically without them.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn PostCard(
    item: PostItem,
    body: String,
    age: String,
    #[prop(optional)] on_seen: Option<Callback<i64>>,
    #[prop(optional)] on_left: Option<Callback<i64>>,
    /// Opens the viewer on one picture; absent where nothing can be pressed.
    #[prop(optional_no_strip)]
    on_open_media: Option<Callback<(Vec<Picture>, usize)>>,
) -> impl IntoView {
    if let Some(seen) = on_seen {
        seen.run(item.item_id);
    }
    if let Some(left) = on_left {
        on_cleanup(move || left.run(item.item_id));
    }

    let status = status_of(&item, body);
    // A profile link stays on this origin: the handle path is read by both the server and the
    // client router. A bare `acct` belongs to the instance the post came from, so qualify it
    // there rather than using the remote profile URL.
    let author_path =
        nodus_ui::links::account_path_for(&item.account_acct, Some(item.instance_host.as_str()));
    let thread_path = format!("/status/{}/{}", item.instance_host, item.status_remote_id);
    let open_media = on_open_media.unwrap_or_else(|| Callback::new(|_| ()));

    view! {
        <StatusCard
            status=status
            age=age
            author_path=author_path
            thread_path=thread_path
            on_open_media=open_media
        />
    }
}

/// Draws a recommendation in the same shape as a timeline status.
///
/// The recommendation carries its author, body, time and counts but not the status's media,
/// poll or emoji, so those fields stay empty; the card is the timeline's card, not a second
/// layout that would drift from it.
fn status_of(item: &PostItem, body: String) -> Status {
    Status {
        id: item.status_id.clone(),
        created_at: item.published_at.clone(),
        content: body,
        visibility: Visibility::Public,
        account: Account {
            id: item.account_acct.clone(),
            acct: item.account_acct.clone(),
            display_name: item.account_display_name.clone(),
            note: String::new(),
            avatar: item.account_avatar_url.clone(),
            avatar_meta: None,
            header: String::new(),
            header_meta: None,
            bot: false,
            locked: false,
            discoverable: None,
            indexable: None,
            noindex: None,
            fields: Vec::new(),
            followers_count: 0,
            following_count: 0,
            statuses_count: 0,
            last_status_at: None,
            // A recommendation never carries a move: the feed ranks posts, not
            // account migrations, and offering a redirect here would point at an
            // account the reader was not looking at.
            moved_to: None,
            also_known_as: Vec::new(),
            emojis: Vec::new(),
        },
        favourites_count: u64::try_from(item.favourites_count).unwrap_or(0),
        reblogs_count: u64::try_from(item.reblogs_count).unwrap_or(0),
        replies_count: u64::try_from(item.replies_count).unwrap_or(0),
        favourited: false,
        reblogged: false,
        bookmarked: false,
        reblog: None,
        quote: None,
        in_reply_to_id: None,
        emojis: item.emojis.iter().map(emoji_of).collect(),
        url: (!item.url.trim().is_empty()).then(|| item.url.clone()),
        sensitive: item.sensitive,
        spoiler_text: item.spoiler_text.clone(),
        language: None,
        content_format: None,
        content_source: None,
        media_attachments: item.media.iter().map(media_of).collect(),
        mentions: Vec::new(),
        tags: Vec::new(),
        poll: None,
        edited_at: None,
        pinned: None,
    }
}

fn media_of(media: &PostMedia) -> MediaAttachment {
    MediaAttachment {
        id: media.id.clone(),
        kind: match media.kind.as_str() {
            "image" => MediaKind::Image,
            "video" => MediaKind::Video,
            "gifv" => MediaKind::Gifv,
            "audio" => MediaKind::Audio,
            _ => MediaKind::Unknown,
        },
        url: media.url.clone(),
        preview_url: media.preview_url.clone(),
        description: media.description.clone(),
        blurhash: media.blurhash.clone(),
        meta_width: media.meta_width,
        meta_height: media.meta_height,
        sensitive: false,
        processing_state: None,
        processing_progress: None,
    }
}

fn emoji_of(emoji: &PostEmoji) -> CustomEmoji {
    CustomEmoji {
        shortcode: emoji.shortcode.clone(),
        url: emoji.url.clone(),
        static_url: emoji.static_url.clone(),
    }
}

/// The feed's post list: a heading, one refresh verb, the cards, and one more page.
///
/// Same four states as the account list, minus the degradation line: a post feed either
/// arrives or it does not. The cards arrive as a callback because each one writes an
/// impression when it leaves the screen, which needs the client's clock.
#[component]
pub fn PostList(
    /// The posts, already in the order they should be read.
    #[prop(into)]
    items: Signal<Vec<PostItem>>,
    /// The last read's refusal, when it had one.
    #[prop(into)]
    error: Signal<Option<String>>,
    /// Whether a read is already on its way.
    #[prop(into)]
    refreshing: Signal<bool>,
    /// The cursor of the next page, when there is one.
    #[prop(into)]
    cursor: Signal<Option<String>>,
    /// Paints one card.
    row: Callback<PostItem, AnyView>,
    /// Asks for the first page again.
    #[prop(optional)]
    on_refresh: Option<Callback<()>>,
    /// Asks for the page after the given cursor.
    #[prop(optional)]
    on_more: Option<Callback<String>>,
    /// A platform trigger for the next page, rendered below the button.
    #[prop(optional_no_strip)]
    auto_more: Option<ChildrenFn>,
    /// Whether the list paints its own heading, refusal and empty card. A page that owns
    /// those states passes `false` and keeps the same list rhythm.
    #[prop(default = true)]
    show_states: bool,
) -> impl IntoView {
    let row = StoredValue::new(row);
    let refresh_disabled = on_refresh.is_none();
    let more_disabled = on_more.is_none();

    view! {
        <Show when=move || show_states>
        <div class="mb-4 flex items-baseline justify-between gap-4">
            <h2 class="text-sm font-medium opacity-70">"Posts to Read"</h2>
            <button
                class="btn btn-ghost btn-sm gap-2"
                disabled=move || refreshing.get() || refresh_disabled
                on:click=move |_| {
                    if let Some(on_refresh) = on_refresh {
                        on_refresh.run(());
                    }
                }
            >
                <Show when=move || refreshing.get()>
                    <span class="loading loading-spinner loading-xs"></span>
                </Show>
                "Refresh"
            </button>
        </div>

        {move || {
            error
                .get()
                .map(|message| {
                    view! {
                        <div class="alert alert-soft alert-error mb-4" role="alert">
                            <span>{message}</span>
                            <button
                                class="btn btn-sm"
                                disabled=refresh_disabled
                                on:click=move |_| {
                                    if let Some(on_refresh) = on_refresh {
                                        on_refresh.run(());
                                    }
                                }
                            >
                                "Retry"
                            </button>
                        </div>
                    }
                })
        }}

        <Show when=move || {
            items.get().is_empty() && !refreshing.get() && error.get().is_none()
        }>
            <EmptyPosts/>
        </Show>
        </Show>

        <ul class="space-y-3 transition-opacity" class:opacity-50=move || refreshing.get()>
            <For each=move || items.get() key=|item| item.item_id let:item>
                {row.with_value(|row| row.run(item))}
            </For>
        </ul>

        {move || {
            cursor
                .get()
                .map(|cursor| {
                    view! {
                        <div class="mt-6">
                            <button
                                class="btn btn-outline btn-sm w-full"
                                disabled=move || refreshing.get() || more_disabled
                                on:click=move |_| {
                                    if let Some(on_more) = on_more {
                                        on_more.run(cursor.clone());
                                    }
                                }
                            >
                                {move || {
                                    if refreshing.get() { "Loading…" } else { "Load more posts" }
                                }}
                            </button>
                        </div>
                    }
                })
        }}
        {auto_more.map(|more| more())}
    }
}

/// Why there is nothing to read, and what changes it.
#[component]
fn EmptyPosts() -> impl IntoView {
    view! {
        <div class="card border border-dashed border-base-300 bg-base-100">
            <div class="card-body items-center gap-2 py-10 text-center">
                <h2 class="card-title text-base">"No Posts Yet"</h2>
                <p class="max-w-sm text-sm opacity-70">
                    "Posts come from the accounts the recommender already knows something about, so this list fills in after the first background sync has fetched some timelines."
                </p>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _};
    use nodus_shared::{PostItem, Reason};

    use super::{PostCard, PostCardProps};

    fn post_item(acct: &str, instance_host: &str) -> PostItem {
        PostItem {
            item_id: 1,
            status_id: "10".to_owned(),
            status_remote_id: "10".to_owned(),
            account_acct: acct.to_owned(),
            account_remote_id: "9".to_owned(),
            account_display_name: "Ada".to_owned(),
            account_avatar_url: String::new(),
            text: "<p>hello</p>".to_owned(),
            published_at: "2026-01-01T00:00:00Z".to_owned(),
            favourites_count: 0,
            reblogs_count: 0,
            replies_count: 0,
            instance_host: instance_host.to_owned(),
            url: String::new(),
            account_url: format!("https://{instance_host}/@{acct}"),
            media: Vec::new(),
            sensitive: false,
            spoiler_text: String::new(),
            emojis: Vec::new(),
            reason: Reason {
                code: "popular".to_owned(),
                support: 0,
                sample_followers: Vec::new(),
                via: None,
            },
        }
    }

    fn render(item: PostItem) -> String {
        Owner::new().with(|| {
            PostCard(PostCardProps {
                item,
                body: "<p>hello</p>".to_owned(),
                age: "1h".to_owned(),
                on_seen: None,
                on_left: None,
                on_open_media: None,
            })
            .to_html()
        })
    }

    #[test]
    fn a_post_card_links_the_author_by_handle_and_never_to_the_remote_profile() {
        let html = render(post_item("alice@remote.example", "remote.example"));
        assert!(html.contains("href=\"/@alice@remote.example\""), "{html}");
        assert!(!html.contains("https://remote.example"), "{html}");
        assert!(!html.contains("/accounts/"), "{html}");
        assert!(
            html.contains("href=\"/status/remote.example/10\""),
            "{html}"
        );
    }

    #[test]
    fn a_bare_author_handle_is_qualified_with_the_posts_instance() {
        let html = render(post_item("ada", "local.example"));
        assert!(html.contains("href=\"/@ada@local.example\""), "{html}");
        assert!(!html.contains("/accounts/"), "{html}");
    }
}
