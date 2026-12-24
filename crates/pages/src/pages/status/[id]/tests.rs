use leptos::prelude::{Owner, RenderHtml as _, Signal};
use nodus_client_core::model::{Account, CustomEmoji, Status, Visibility};

use super::{ThreadPage, ThreadPageProps};

fn account(acct: &str, display_name: &str) -> Account {
    Account {
        id: "9".to_owned(),
        acct: acct.to_owned(),
        display_name: display_name.to_owned(),
        note: String::new(),
        avatar: String::new(),
        avatar_meta: None,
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
    }
}

fn status(id: &str, content: &str, emojis: Vec<CustomEmoji>) -> Status {
    Status {
        id: id.to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        content: content.to_owned(),
        visibility: Visibility::Public,
        account: account("ada@local.example", "Ada"),
        favourites_count: 0,
        reblogs_count: 0,
        replies_count: 0,
        favourited: false,
        reblogged: false,
        bookmarked: false,
        reblog: None,
        quote: None,
        in_reply_to_id: None,
        emojis,
        url: None,
        sensitive: false,
        spoiler_text: String::new(),
        language: None,
        content_format: None,
        content_source: None,
        media_attachments: Vec::new(),
        mentions: Vec::new(),
        tags: Vec::new(),
        poll: None,
        edited_at: None,
        pinned: None,
    }
}

fn render_thread(focused: Status) -> String {
    Owner::new().with(|| {
        ThreadPage(ThreadPageProps {
            ancestors: Vec::new(),
            focused,
            replies: Signal::derive(Vec::new),
            card: None,
            age_of: None,
            reply_slot: None,
        })
        .to_html()
    })
}

#[test]
fn a_thread_post_without_a_quote_draws_no_quote_card() {
    let html = render_thread(status("1", "<p>plain</p>", Vec::new()));
    assert!(!html.contains("data-quote"), "{html}");
}

#[test]
fn a_thread_post_with_a_quote_draws_the_quoted_post_once() {
    let mut nested = status("118", "<p>deeply nested secret</p>", Vec::new());
    nested.id = "118".to_owned();
    let wave = CustomEmoji {
        shortcode: "wave".to_owned(),
        url: "https://cdn.test/wave.png".to_owned(),
        static_url: None,
    };
    let mut quoted = status("119", "<p>quoted :wave:</p>", vec![wave]);
    quoted.account = account("bob@remote.example", "Bob");
    quoted.url = Some("https://remote.example/@bob/119".to_owned());
    quoted.quote = Some(Box::new(nested));
    let mut focused = status("120", "<p>quoting</p>", Vec::new());
    focused.quote = Some(Box::new(quoted));

    let html = render_thread(focused);

    assert_eq!(
        html.matches("<aside data-quote").count(),
        1,
        "a quote is drawn one level deep: {html}"
    );
    assert!(
        html.contains("href=\"/status/remote.example/119\""),
        "{html}"
    );
    assert!(html.contains("quoted"), "{html}");
    assert!(html.contains("src=\"https://cdn.test/wave.png\""), "{html}");
    assert!(!html.contains("deeply nested secret"), "{html}");
}
