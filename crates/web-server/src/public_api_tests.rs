use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use super::{
    Before, BodyReadError, FetchedImage, IMAGE_REFERENCE_CACHE_MAX, IMAGE_REFERENCE_TTL,
    ImageQuery, ImageReferenceDecision, MAX_IMAGE_URL_BYTES, Read, answers_for,
    context_from_origin, edges_from_origin, from_origin, host_of, host_valid, hydrated_account,
    hydrated_status, image_content_type, image_reference_cache_get, image_reference_cache_get_at,
    image_reference_cache_insert, image_reference_cache_put, image_reference_cache_put_until,
    names_this_host, proxy_image, read_bounded, read_json, referenced_check_path,
    referenced_image_allowed, resolve_search_path, row_names_handle, searched_account_id,
    statuses_from_origin, stored_account_id, stored_lookup_path, valid_image_target, with_meta,
};
use axum::body::to_bytes;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use nodus_client_core::model::{Account, MediaKind, Status, Visibility};
use serde_json::json;

/// A complete origin account, including the members the SDK model requires.
fn origin_account() -> serde_json::Value {
    json!({
        "id": "1",
        "acct": "alice@remote.example",
        "display_name": "Alice",
        "note": "<p>bio</p>",
        "url": "https://remote.example/@alice",
        "avatar": "https://remote.example/a.png",
        "header": "https://remote.example/h.png",
        "avatar_meta": {"original": {"width": 64, "height": 64}},
        "header_meta": {
            "original": {"width": 1500, "height": 500, "size": "1500x500", "aspect": 3.0},
            "small": null
        },
        "language": "ja",
        "location": "Tokyo",
        "birthday": "1995-04-12",
        "avatar_blurhash": "LEHV6nWB2yk8pyo0adR*.7kCMdnj",
        "banner_blurhash": "LGF5]+Yk^6#M@-5c,1J5@[or[Q6.",
        "followers_count": 10,
        "following_count": 5,
        "statuses_count": 42,
        "last_status_at": "2026-01-02T00:00:00Z",
        "bot": true,
        "locked": true,
        "created_at": "2020-01-01T00:00:00Z",
        "discoverable": true,
        "indexable": false,
        "noindex": false,
        "moved_to": {
            "id": "2",
            "uri": "https://remote.example/users/alice2",
            "url": "https://remote.example/@alice2",
            "username": "alice2",
            "acct": "alice2@remote.example",
            "domain": "remote.example"
        },
        "alsoKnownAs": ["2"],
        "fields": [{"name": "Blog", "value": "https://example.test"}],
        "emojis": [{
            "shortcode": "blob",
            "url": "https://remote.example/emoji/blob.png",
            "static_url": null
        }],
        "roles": [{
            "name": "18+",
            "color": "#ff0000",
            "icon_url": "https://remote.example/role/18.png",
            "icon_blurhash": "L6PZfSi_.AyE_3t7t7R**0o#DgR4",
            "description": "Adults only",
            "badge": true
        }],
        "avatarDecorations": [{
            "id": "deco-1",
            "url": "https://remote.example/deco.png",
            "angle": 0.25,
            "flipH": true,
            "offsetX": 0.1,
            "offsetY": -0.2,
            "showBelow": true
        }]
    })
}

fn hydrated_post_without_quote() -> serde_json::Value {
    let account = json!({
        "id": "1",
        "acct": "alice@remote.example",
        "display_name": "Alice",
        "emojis": [{
            "shortcode": "blob",
            "url": "https://remote.example/emoji/blob.png",
            "static_url": null
        }]
    });
    hydrated_status(
        &json!({
            "id": "119",
            "published": "2026-01-01T00:00:00Z",
            "content": "<p>hello</p>"
        }),
        &account,
    )
}

#[test]
fn hydration_forwards_the_account_members_the_origin_sent() {
    let forwarded = hydrated_account(&origin_account());
    let decoded: Account = serde_json::from_value(forwarded.clone())
        .expect("forwarded account decodes as the SDK model");
    assert_eq!(decoded.id, "1");
    assert_eq!(decoded.acct, "alice@remote.example");
    assert_eq!(decoded.display_name, "Alice");
    assert_eq!(decoded.statuses_count, 42);
    assert_eq!(decoded.followers_count, 10);
    assert_eq!(decoded.following_count, 5);
    assert_eq!(
        decoded.last_status_at.as_deref(),
        Some("2026-01-02T00:00:00Z")
    );
    assert!(decoded.bot);
    assert!(decoded.locked);
    assert_eq!(decoded.discoverable, Some(true));
    assert_eq!(decoded.indexable, Some(false));
    assert_eq!(decoded.noindex, Some(false));
    assert_eq!(
        decoded.moved_to.as_ref().map(|moved| moved.acct.as_str()),
        Some("alice2@remote.example")
    );
    assert_eq!(decoded.also_known_as, vec!["2".to_owned()]);
    assert_eq!(decoded.fields[0].name, "Blog");
    assert_eq!(decoded.fields[0].value, "https://example.test");
    assert_eq!(decoded.emojis[0].shortcode, "blob");
    assert_eq!(decoded.roles[0].name, "18+");
    assert_eq!(
        decoded.roles[0].icon_blurhash.as_deref(),
        Some("L6PZfSi_.AyE_3t7t7R**0o#DgR4")
    );
    assert!(decoded.roles[0].badge);
    assert_eq!(decoded.language.as_deref(), Some("ja"));
    assert_eq!(decoded.location.as_deref(), Some("Tokyo"));
    assert_eq!(decoded.birthday.as_deref(), Some("1995-04-12"));
    assert_eq!(
        decoded.avatar_blurhash.as_deref(),
        Some("LEHV6nWB2yk8pyo0adR*.7kCMdnj")
    );
    assert_eq!(
        decoded.banner_blurhash.as_deref(),
        Some("LGF5]+Yk^6#M@-5c,1J5@[or[Q6.")
    );
    assert_eq!(decoded.avatar_decorations.len(), 1);
    assert_eq!(decoded.avatar_decorations[0].id, "deco-1");
    assert_eq!(
        decoded.avatar_decorations[0].url,
        "https://remote.example/deco.png"
    );
    assert!(decoded.avatar_decorations[0].flip_h);
    assert!(decoded.avatar_decorations[0].show_below);
    // The origin reported width and height only; the SDK model also needs size and aspect.
    assert_eq!(decoded.avatar_shape(), Some((64, 64)));
    assert_eq!(decoded.header_shape(), Some((1500, 500)));
    assert_eq!(forwarded["avatar_meta"]["original"]["size"], json!("64x64"));
    assert_eq!(
        forwarded["header_meta"]["original"]["size"],
        json!("1500x500")
    );

    let defaulted = hydrated_account(&json!({"id": "1", "acct": "alice@remote.example"}));
    let decoded: Account =
        serde_json::from_value(defaulted).expect("a minimal origin account still decodes");
    assert_eq!(decoded.statuses_count, 0);
    assert_eq!(decoded.followers_count, 0);
    assert!(!decoded.bot);
    assert!(decoded.fields.is_empty());
    assert!(decoded.also_known_as.is_empty());
    assert!(decoded.avatar_decorations.is_empty());
    assert_eq!(decoded.language, None);
    assert_eq!(decoded.location, None);
    assert_eq!(decoded.birthday, None);
    assert_eq!(decoded.avatar_blurhash, None);
    assert_eq!(decoded.banner_blurhash, None);
    assert_eq!(decoded.avatar_shape(), None);
}

#[test]
fn hydration_forwards_status_members_and_media_when_the_origin_sends_them() {
    let account = origin_account();
    let post = json!({
        "id": "123",
        "published": "2026-01-01T00:00:00Z",
        "content": "<p>media</p>",
        "url": "https://remote.example/@alice/123",
        "visibility": "unlisted",
        "favourites_count": 7,
        "reblogs_count": 3,
        "replies_count": 2,
        "favourited": true,
        "reblogged": true,
        "bookmarked": true,
        "in_reply_to_id": "120",
        "language": "en",
        "edited_at": "2026-01-02T00:00:00Z",
        "pinned": true,
        "mentions": [{"id": "2", "username": "bob", "acct": "bob@remote.example", "url": "https://remote.example/@bob"}],
        "tags": [{"id": "t1", "name": "rust", "url": "https://remote.example/tags/rust"}],
        "poll": {
            "id": "p1",
            "expires_at": null,
            "expired": false,
            "multiple": false,
            "votes_count": 1,
            "voters_count": 1,
            "voted": false,
            "own_votes": [],
            "options": [{"title": "Yes", "votes_count": 1}],
            "emojis": []
        },
        "reblog": {"id": "119", "content": "<p>boosted</p>"},
        "media": [{
            "id": "m1",
            "kind": "image",
            "url": "https://remote.example/m1.png",
            "preview_url": "https://remote.example/m1-small.png",
            "description": "a diagram",
            "width": 640,
            "height": 480,
            "blurhash": "LEHV6nWB2yk8pyo0adR*.7kCMdnj",
            "sensitive": true
        }]
    });
    let forwarded = hydrated_status(&post, &account);
    let decoded: Status = serde_json::from_value(forwarded.clone())
        .expect("forwarded status with a boost decodes as the SDK model");
    assert_eq!(decoded.id, "123");
    assert_eq!(decoded.visibility, Visibility::Unlisted);
    assert_eq!(decoded.favourites_count, 7);
    assert_eq!(decoded.reblogs_count, 3);
    assert_eq!(decoded.replies_count, 2);
    assert!(decoded.favourited);
    assert!(decoded.reblogged);
    assert!(decoded.bookmarked);
    assert_eq!(decoded.in_reply_to_id.as_deref(), Some("120"));
    assert_eq!(decoded.language.as_deref(), Some("en"));
    assert_eq!(decoded.edited_at.as_deref(), Some("2026-01-02T00:00:00Z"));
    assert_eq!(decoded.pinned, Some(true));
    assert_eq!(decoded.mentions[0].username, "bob");
    assert_eq!(decoded.mentions[0].acct, "bob@remote.example");
    assert_eq!(decoded.tags[0].name, "rust");
    assert_eq!(
        decoded.poll.as_ref().map(|poll| poll.id.as_str()),
        Some("p1")
    );
    assert_eq!(
        decoded
            .poll
            .as_ref()
            .and_then(|poll| poll.options.first())
            .map(|option| option.title.as_str()),
        Some("Yes")
    );
    let reblog = decoded
        .reblog
        .as_deref()
        .expect("the boost survives conversion");
    assert_eq!(reblog.id, "119");
    assert_eq!(reblog.account.id, "1");
    assert_eq!(reblog.visibility, Visibility::Public);
    assert_eq!(decoded.media_attachments[0].id, "m1");
    assert_eq!(decoded.media_attachments[0].kind, MediaKind::Image);
    assert_eq!(decoded.media_attachments[0].meta_width, Some(640));
    assert_eq!(decoded.media_attachments[0].meta_height, Some(480));
    assert!(decoded.media_attachments[0].sensitive);
    assert_eq!(
        decoded.media_attachments[0].blurhash.as_deref(),
        Some("LEHV6nWB2yk8pyo0adR*.7kCMdnj")
    );
    assert_eq!(forwarded["reblog"]["created_at"], json!(""));
    assert_eq!(forwarded["media_attachments"][0]["type"], json!("image"));

    let plain = hydrated_status(
        &json!({"id": "124", "published": "2026-01-01T00:00:00Z", "content": "<p>plain</p>"}),
        &account,
    );
    let decoded: Status =
        serde_json::from_value(plain.clone()).expect("a plain hydrated status decodes");
    assert_eq!(decoded.visibility, Visibility::Public);
    assert_eq!(decoded.favourites_count, 0);
    assert_eq!(decoded.reblogs_count, 0);
    assert!(!decoded.favourited);
    assert!(!decoded.reblogged);
    assert!(!decoded.bookmarked);
    assert!(decoded.reblog.is_none());
    assert!(decoded.in_reply_to_id.is_none());
    assert!(decoded.mentions.is_empty());
    assert!(decoded.tags.is_empty());
    assert!(decoded.poll.is_none());
    assert_eq!(plain["reblog"], serde_json::Value::Null);
}

#[test]
fn hydration_forwards_account_roles_and_defaults_them_empty() {
    let roles = json!([{
        "name": "18+",
        "color": "#ff0000",
        "icon_url": "https://remote.example/role/18.png",
        "icon_blurhash": "L6PZfSi_.AyE_3t7t7R**0o#DgR4",
        "description": "Adults only",
        "badge": true
    }]);
    let forwarded = hydrated_account(&json!({
        "id": "1",
        "acct": "alice@remote.example",
        "roles": roles,
        "avatar_decorations": [{
            "id": "hat",
            "url": "https://remote.example/hat.png",
            "angle": 0.0,
            "flip_h": false,
            "offset_x": 0.0,
            "offset_y": 0.1,
            "show_below": false
        }]
    }));
    let decoded: Account = serde_json::from_value(forwarded).expect("roles decode");
    assert_eq!(decoded.roles[0].name, "18+");
    assert_eq!(
        decoded.roles[0].icon_blurhash.as_deref(),
        Some("L6PZfSi_.AyE_3t7t7R**0o#DgR4")
    );
    assert!(decoded.roles[0].badge);
    assert_eq!(decoded.avatar_decorations.len(), 1);
    assert_eq!(decoded.avatar_decorations[0].id, "hat");

    let defaulted = hydrated_account(&json!({
        "id": "1",
        "acct": "alice@remote.example"
    }));
    let decoded: Account = serde_json::from_value(defaulted).expect("empty roles decode");
    assert!(decoded.roles.is_empty());
    assert!(decoded.avatar_decorations.is_empty());
}

#[test]
fn hydration_forwards_a_quote_or_answers_null_and_forwards_account_emojis() {
    let without = hydrated_post_without_quote();
    let decoded: Status =
        serde_json::from_value(without.clone()).expect("a status without a quote decodes");
    assert!(decoded.quote.is_none());
    assert_eq!(decoded.account.emojis[0].shortcode, "blob");
    assert_eq!(without["quote"], serde_json::Value::Null);

    let account = origin_account();
    let with = hydrated_status(
        &json!({
            "id": "120",
            "published": "2026-01-01T00:00:00Z",
            "content": "<p>quoting</p>",
            "quote": {"id": "119", "content": "<p>quoted</p>"}
        }),
        &account,
    );
    let decoded: Status =
        serde_json::from_value(with).expect("a status with a partial quote still decodes");
    let quote = decoded
        .quote
        .as_deref()
        .expect("the quote survives conversion");
    assert_eq!(quote.id, "119");
    assert_eq!(quote.account.id, "1");
}

#[test]
fn hydration_forwards_preview_cards_and_reactions_and_defaults_them_empty() {
    let account = origin_account();
    let without = hydrated_status(
        &json!({
            "id": "121",
            "published": "2026-01-01T00:00:00Z",
            "content": "<p>plain</p>"
        }),
        &account,
    );
    let decoded: Status = serde_json::from_value(without.clone()).expect("plain status decodes");
    assert!(decoded.card.is_none());
    assert!(decoded.reactions.is_empty());
    assert_eq!(without["card"], serde_json::Value::Null);
    assert_eq!(without["reactions"], serde_json::json!([]));

    let card = json!({
        "url": "https://example.test/article",
        "title": "A page",
        "description": "Description",
        "type": "link",
        "kind": "link"
    });
    let with = hydrated_status(
        &json!({
            "id": "122",
            "published": "2026-01-01T00:00:00Z",
            "content": "<p>with card</p>",
            "card": card,
            "reactions": [{"reaction": "👍", "count": 2}]
        }),
        &account,
    );
    let decoded: Status = serde_json::from_value(with).expect("card and reactions decode");
    assert_eq!(
        decoded.card.as_ref().map(|card| card.title.as_str()),
        Some("A page")
    );
    assert_eq!(decoded.reactions[0].reaction, "👍");
    assert_eq!(decoded.reactions[0].count, 2);
}

/// A post this origin copied from `host`: its own links name the instance that holds it.
fn copied_post(host: &str) -> serde_json::Value {
    json!({
        "id": "01m7yzm11115gn85zsr68vhcx4",
        "uri": format!("https://{host}/@ada/01m7yzm11115gn85zsr68vhcx4"),
        "url": format!("https://{host}/@ada/01m7yzm11115gn85zsr68vhcx4"),
        "content": "<p>hello</p>"
    })
}

#[tokio::test]
async fn a_matching_host_row_is_answered_from_this_origin() {
    let response = from_origin(
        Read::Post,
        None,
        Some(copied_post("mastodon.test")),
        "mastodon.test",
    )
    .expect("a row that names the requested host answers from here");
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap_or_default();
    assert!(
        String::from_utf8_lossy(&body).contains("mastodon.test"),
        "the row itself is handed back"
    );
}

#[tokio::test]
async fn a_signed_in_reader_is_answered_a_stored_peer_post_from_this_origin() {
    let response = from_origin(
        Read::Post,
        Some("token"),
        Some(copied_post("mastodon.test")),
        "mastodon.test",
    )
    .expect("the session must not send the reader to a peer that never had the id");
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap_or_default();
    assert!(String::from_utf8_lossy(&body).contains("hello"));
}

#[test]
fn a_signed_in_read_of_an_id_this_origin_does_not_hold_still_relays() {
    // The peer's own numbering: nothing here answers, so the handler must fall
    // through to the relay and its honest 502/404.
    assert!(from_origin(Read::Post, Some("token"), None, "mastodon.test").is_none());
}

#[test]
fn a_stored_row_that_names_another_instance_is_refused_for_a_signed_in_reader() {
    assert!(
        from_origin(
            Read::Post,
            Some("token"),
            Some(copied_post("nodus.test")),
            "mastodon.test"
        )
        .is_none()
    );
}

#[test]
fn a_row_that_lives_here_is_refused_under_another_instance() {
    // The live case: ada's local post read through a permalink naming the peer.
    assert!(!answers_for(&copied_post("nodus.test"), "mastodon.test"));
    assert!(
        from_origin(
            Read::Post,
            None,
            Some(copied_post("nodus.test")),
            "mastodon.test"
        )
        .is_none()
    );
    // The port a deployment may carry is not part of the name.
    assert!(answers_for(&copied_post("nodus.test"), "nodus.test"));
    assert!(answers_for(
        &copied_post("mastodon.test:18443"),
        "mastodon.test"
    ));
    // A row that names no host proves nothing, so it is refused too.
    assert!(!answers_for(
        &json!({"id": "1", "content": "<p>hello</p>"}),
        "mastodon.test"
    ));
}

#[tokio::test]
async fn an_anonymous_profile_read_prefers_this_origin() {
    let profile = json!({
        "id": "01m7yznagw96czhm7tzaqyk8w6",
        "acct": "ada@mastodon.test",
        "url": "https://mastodon.test/@ada",
        "display_name": "Ada"
    });
    let response = from_origin(Read::Profile, None, Some(profile.clone()), "mastodon.test")
        .expect("an anonymous reader is served the stored profile");
    assert_eq!(response.status(), StatusCode::OK);
    // A signed-in reader keeps the relay to their home instance.
    assert!(from_origin(Read::Profile, Some("token"), Some(profile), "mastodon.test").is_none());
    assert!(from_origin(Read::Profile, None, None, "mastodon.test").is_none());
}

#[test]
fn a_stored_context_is_answered_when_its_focal_post_lives_on_the_requested_host() {
    let focal = copied_post("mastodon.test");
    let thread = json!({
        "ancestors": [copied_post("mastodon.test"), copied_post("nodus.test")],
        "descendants": [json!({
            "id": "01m7yzm222215gn85zsr68vhcx4",
            "uri": null,
            "url": "https://nodus.test/@ada/01m7yzm222215gn85zsr68vhcx4",
            "reblog": copied_post("third.test")
        })]
    });

    assert!(
        context_from_origin(&focal, Some(thread.clone()), "mastodon.test").is_some(),
        "foreign replies and local boost wrappers are part of a federated thread"
    );
    assert!(
        context_from_origin(
            &copied_post("nodus.test"),
            Some(thread.clone()),
            "mastodon.test"
        )
        .is_none(),
        "a focal row naming another instance must not answer under this host"
    );
    assert!(
        context_from_origin(&focal, Some(json!({})), "mastodon.test").is_none(),
        "a thread needs both ancestors and descendants"
    );
    assert!(context_from_origin(&focal, None, "mastodon.test").is_none());
}

#[test]
fn a_stored_status_list_is_answered_when_its_account_lives_on_the_requested_host() {
    let account = json!({
        "id": "01m7yznagw96czhm7tzaqyk8w6",
        "acct": "ada@mastodon.test",
        "url": "https://mastodon.test/@ada"
    });
    let statuses = json!([
        copied_post("mastodon.test"),
        json!({
            "id": "01m7yzm333315gn85zsr68vhcx4",
            "uri": null,
            "url": "https://nodus.test/@ada/01m7yzm333315gn85zsr68vhcx4",
            "reblog": copied_post("third.test")
        })
    ]);

    assert!(
        statuses_from_origin(&account, Some(statuses.clone()), "mastodon.test").is_some(),
        "a local boost wrapper on the page must not refuse the account's list"
    );
    assert!(
        statuses_from_origin(
            &json!({"id": "1", "acct": "ada@nodus.test", "url": "https://nodus.test/@ada"}),
            Some(statuses.clone()),
            "mastodon.test"
        )
        .is_none(),
        "an account row naming another instance must not answer under this host"
    );
    assert!(
        statuses_from_origin(
            &account,
            Some(json!({"error": "not a list"})),
            "mastodon.test"
        )
        .is_none()
    );
    assert!(statuses_from_origin(&account, None, "mastodon.test").is_none());
}

#[test]
fn a_stored_graph_list_is_answered_when_its_account_lives_on_the_requested_host() {
    let account = json!({
        "id": "01m7yznagw96czhm7tzaqyk8w6",
        "acct": "ada@mastodon.test",
        "url": "https://mastodon.test/@ada"
    });
    let followers = json!([{"id": "2", "acct": "bob@mastodon.test"}]);

    assert!(
        edges_from_origin(&account, Some(followers.clone()), "mastodon.test").is_some(),
        "a graph list is answered for the account row the address named"
    );
    assert!(
        edges_from_origin(&account, Some(json!([])), "mastodon.test").is_some(),
        "an empty stored list is still a valid answer"
    );
    assert!(
        edges_from_origin(&account, Some(followers), "other.test").is_none(),
        "an account row naming another instance must not answer under this host"
    );
    assert!(edges_from_origin(&account, Some(json!({"error": "nope"})), "mastodon.test").is_none());
    assert!(edges_from_origin(&account, None, "mastodon.test").is_none());
}

#[test]
fn stored_lookup_path_encodes_the_handle_and_rejects_unsafe_addresses() {
    assert_eq!(
        stored_lookup_path("misskey.io", "coffee_oishii").as_deref(),
        Some("/api/v1/accounts/lookup?acct=coffee_oishii%40misskey.io")
    );
    assert_eq!(
        stored_lookup_path("mastodon.test:8443", "a-b.c_d").as_deref(),
        Some("/api/v1/accounts/lookup?acct=a-b.c_d%40mastodon.test%3A8443")
    );
    for (host, segment) in [
        ("misskey.io", ".."),
        ("misskey.io", "a/b"),
        ("misskey.io", "a?b"),
        ("misskey.io", "a&type=accounts"),
        ("misskey.io", ""),
        ("127.0.0.1", "ada"),
        ("https://misskey.io", "ada"),
    ] {
        assert!(
            stored_lookup_path(host, segment).is_none(),
            "expected {host:?}/{segment:?} to be refused"
        );
    }
}

#[test]
fn resolve_search_path_encodes_the_profile_address_whole() {
    assert_eq!(
        resolve_search_path("misskey.io", "coffee_oishii").as_deref(),
        Some(
            "/api/v2/search?q=https%3A%2F%2Fmisskey.io%2F%40coffee_oishii&resolve=true&type=accounts&limit=1"
        )
    );
    for (host, segment) in [
        ("misskey.io", "a&type=statuses"),
        ("misskey.io", "../admin"),
        ("misskey.io", ""),
        ("169.254.169.254", "ada"),
        ("https://misskey.io", "ada"),
    ] {
        assert!(
            resolve_search_path(host, segment).is_none(),
            "expected {host:?}/{segment:?} to be refused"
        );
    }
}

#[test]
fn a_stored_account_row_answers_only_for_its_host_and_a_safe_id() {
    let row = json!({
        "id": "01m7yznagw96czhm7tzaqyk8w6",
        "acct": "coffee_oishii@misskey.io",
        "url": "https://misskey.io/@coffee_oishii"
    });
    assert_eq!(
        stored_account_id(&row, "misskey.io"),
        Some("01m7yznagw96czhm7tzaqyk8w6")
    );
    assert!(stored_account_id(&row, "mastodon.test").is_none());
    assert!(
        stored_account_id(
            &json!({"id": "../admin", "url": "https://misskey.io/@ada"}),
            "misskey.io"
        )
        .is_none(),
        "an id that is not a safe path segment is refused"
    );
    assert!(
        stored_account_id(
            &json!({"id": "", "url": "https://misskey.io/@ada"}),
            "misskey.io"
        )
        .is_none()
    );
    assert!(
        stored_account_id(&json!({"id": "1"}), "misskey.io").is_none(),
        "a row that names no host proves nothing"
    );
}

#[test]
fn a_row_names_a_handle_by_username_or_acct_without_case() {
    assert!(row_names_handle(
        &json!({"username": "Coffee_Oishii", "acct": "Coffee_Oishii@misskey.io"}),
        "coffee_oishii"
    ));
    assert!(row_names_handle(
        &json!({"acct": "@ada@mastodon.test"}),
        "ada"
    ));
    assert!(row_names_handle(&json!({"username": "@ada"}), "@ada"));
    assert!(!row_names_handle(
        &json!({"username": "ada", "acct": "ada@mastodon.test"}),
        "bob"
    ));
    assert!(!row_names_handle(&json!({"id": "1"}), "ada"));
}

#[test]
fn a_resolve_search_answer_must_name_the_requested_handle_and_host() {
    let found = json!({
        "accounts": [{
            "id": "9abc",
            "username": "coffee_oishii",
            "acct": "coffee_oishii@misskey.io",
            "url": "https://misskey.io/@coffee_oishii"
        }]
    });
    assert_eq!(
        searched_account_id(&found, "misskey.io", "coffee_oishii"),
        Some("9abc")
    );
    assert!(searched_account_id(&found, "mastodon.test", "coffee_oishii").is_none());
    assert!(
        searched_account_id(&found, "misskey.io", "coffee_oishi").is_none(),
        "a typo must not be answered by a nearby account on the same host"
    );
    assert!(searched_account_id(&json!({"accounts": []}), "misskey.io", "coffee_oishii").is_none());
    assert!(searched_account_id(&json!({"statuses": []}), "misskey.io", "coffee_oishii").is_none());
}

#[test]
fn host_of_reads_a_name_through_a_scheme_path_or_port() {
    assert_eq!(host_of("https://nodus.test"), "nodus.test");
    assert_eq!(host_of("nodus.test:18443"), "nodus.test");
    assert_eq!(host_of("https://nodus.test/status/1"), "nodus.test");
    assert_eq!(host_of("nodus.test"), "nodus.test");
    // A colon that is not a port (an IPv6 literal) is left alone.
    assert_eq!(host_of("[::1]"), "[::1]");
}

#[test]
fn host_valid_accepts_public_domains_and_ports() {
    assert!(host_valid("mastodon.social"));
    assert!(host_valid("fosstodon.org:8443"));
    assert!(host_valid("sub.domain.example"));
}

#[test]
fn host_valid_rejects_ssrf_and_malformed_hosts() {
    for bad in [
        "",
        "..",
        "...",
        ".example.com",
        "example.com.",
        "a..b",
        "localhost",
        "foo.localhost",
        "metadata.google.internal",
        "printer.local",
        "127.0.0.1",
        "127.0.0.1:8080",
        "127.1",
        "0x7f.0.0.1",
        "0177.0.0.1",
        "0.0.0.0",
        "10.0.0.1",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "224.0.0.1",
        "::1",
        "[::1]",
        "::ffff:127.0.0.1",
        "example.com:0",
        "example.com:99999",
        "example.com:80:80",
        "https://mastodon.social",
    ] {
        assert!(!host_valid(bad), "expected host_valid({bad:?}) to be false");
    }
}

#[test]
fn an_image_proxy_target_must_be_a_public_https_url() {
    for good in [
        "https://holos.finn.win/img/icon.png?v=1",
        "https://discover.holos.social/img/icon.png?v=1",
        "https://mastodon.social/system/accounts/avatars/1/original/a.png",
    ] {
        assert!(
            valid_image_target(good).is_some(),
            "expected {good} to be fetchable"
        );
    }

    for bad in [
        "http://holos.finn.win/img/icon.png?v=1",
        "https://localhost/img/icon.png",
        "https://foo.localhost/img/icon.png",
        "https://127.0.0.1/img/icon.png",
        "https://169.254.169.254/latest/meta-data/",
        "https://10.0.0.1/img/icon.png",
        "https://192.168.1.1/img/icon.png",
        "https://user:pass@holos.finn.win/img/icon.png",
        "https://user@holos.finn.win/img/icon.png",
        "file:///etc/passwd",
        "ftp://holos.finn.win/img/icon.png",
        "data:image/png;base64,AAAA",
        "/public-api/image?url=https%3A%2F%2Fholos.finn.win%2Fimg%2Ficon.png",
        "not a url",
        "",
    ] {
        assert!(
            valid_image_target(bad).is_none(),
            "expected {bad:?} to be refused"
        );
    }
}

#[test]
fn an_image_target_on_this_host_is_refused() {
    let target = |raw: &str| valid_image_target(raw).expect("a public https target");

    assert!(
        names_this_host(
            &target("https://nodus.test/media/1/avatar"),
            Some("nodus.test")
        ),
        "a picture on this host is not remote"
    );
    assert!(
        names_this_host(
            &target("https://NODUS.test:18443/media/1/avatar"),
            Some("nodus.test:18443")
        ),
        "the host compares without case and without its port"
    );
    assert!(!names_this_host(
        &target("https://far.example/media/1/avatar"),
        Some("nodus.test")
    ));
    assert!(
        !names_this_host(
            &target("https://nodus.test.example/media/1/avatar"),
            Some("nodus.test")
        ),
        "a host that merely starts with this one is another host"
    );
    assert!(
        !names_this_host(&target("https://nodus.test/media/1/avatar"), None),
        "an unknown local host refuses nothing"
    );
}

#[test]
fn only_raster_images_are_relayed_with_an_allowlisted_content_type() {
    let relayed = |value: &str| {
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(
            axum::http::header::CONTENT_TYPE,
            axum::http::header::HeaderValue::from_str(value).expect("a valid header value"),
        );
        image_content_type(&headers)
    };
    for good in [
        "image/png",
        "image/jpeg",
        "image/gif",
        "image/webp",
        "image/avif",
        "image/bmp",
        "image/x-icon",
        "image/vnd.microsoft.icon",
        "image/PNG; charset=binary",
    ] {
        assert!(relayed(good).is_some(), "expected {good} to be relayed");
    }
    for bad in [
        "image/svg+xml",
        "text/html; charset=utf-8",
        "application/octet-stream",
        "application/json",
        "text/plain",
        "",
    ] {
        assert!(relayed(bad).is_none(), "expected {bad:?} to be refused");
    }
    assert!(image_content_type(&axum::http::HeaderMap::new()).is_none());
}

/// A one-shot HTTP server returning raw bytes, so a test can omit `Content-Length`.
async fn raw_body_server(response: &'static [u8]) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut stream, _)) = listener.accept().await {
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request).await;
            let _ = stream.write_all(response).await;
        }
    });
    format!("http://{addr}/")
}

#[tokio::test]
async fn relay_read_rejects_an_oversized_chunked_body() {
    let url =
        raw_body_server(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n0123456789abcdef").await;
    let response = reqwest::Client::new()
        .get(url)
        .send()
        .await
        .expect("test server answered");
    let error = read_bounded(response, 8)
        .await
        .expect_err("a body over the cap must not be buffered");
    assert!(matches!(error, BodyReadError::TooLarge), "{error:?}");
}

#[tokio::test]
async fn relay_read_rejects_an_oversized_content_length() {
    let url = raw_body_server(
        b"HTTP/1.1 200 OK\r\nContent-Length: 16\r\nConnection: close\r\n\r\n0123456789abcdef",
    )
    .await;
    let response = reqwest::Client::new()
        .get(url)
        .send()
        .await
        .expect("test server answered");
    let error = read_bounded(response, 8)
        .await
        .expect_err("a declared oversized body must be refused before reading");
    assert!(matches!(error, BodyReadError::TooLarge), "{error:?}");
}

#[tokio::test]
async fn relay_read_accepts_a_body_at_the_cap() {
    let url =
        raw_body_server(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello")
            .await;
    let response = reqwest::Client::new()
        .get(url)
        .send()
        .await
        .expect("test server answered");
    let body = read_bounded(response, 5).await.expect("body at the cap");
    assert_eq!(body, b"hello");
}

#[tokio::test]
async fn json_read_rejects_an_oversized_body() {
    let url = raw_body_server(
        b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"padding\":\"0123456789abcdef\"}",
    )
    .await;
    let response = reqwest::Client::new()
        .get(url)
        .send()
        .await
        .expect("test server answered");
    assert!(
        read_json(response, 8).await.is_none(),
        "a lookup must share the relay's byte cap, not buffer the whole body"
    );
}

#[test]
fn a_relayed_page_query_keeps_the_cursor_and_limit() {
    let first = Before::first();
    assert_eq!(first.query(None), "", "the first page adds no query");
    assert_eq!(
        first.query(Some(20)),
        "?limit=20",
        "account statuses keep their documented page size"
    );

    let paged = Before {
        max_id: Some("01HZY9".to_owned()),
        limit: Some(10),
        ..Before::default()
    };
    assert_eq!(paged.query(None), "?limit=10&max_id=01HZY9");
    assert_eq!(paged.query(Some(20)), "?limit=10&max_id=01HZY9");

    let pinned = Before {
        pinned: Some(true),
        ..Before::default()
    };
    assert_eq!(pinned.query(Some(10)), "?limit=10&pinned=true");
}

#[test]
fn a_relayed_page_forwards_link_and_pending_headers() {
    let response = with_meta(
        StatusCode::OK.into_response(),
        Some(r#"</api/v1/statuses/1/context?max_id=9>; rel="next""#),
        Some("pending"),
    );
    assert_eq!(
        response
            .headers()
            .get(header::LINK)
            .and_then(|value| value.to_str().ok()),
        Some(r#"</api/v1/statuses/1/context?max_id=9>; rel="next""#)
    );
    assert_eq!(
        response
            .headers()
            .get("x-nodus-backfill")
            .and_then(|value| value.to_str().ok()),
        Some("pending")
    );

    let noise = with_meta(StatusCode::OK.into_response(), None, Some("not-a-state"));
    assert!(
        noise.headers().get("x-nodus-backfill").is_none(),
        "an unrecognised backfill header must not be relayed"
    );
}

#[tokio::test]
async fn json_read_accepts_a_body_within_the_cap() {
    let url = raw_body_server(
        b"HTTP/1.1 200 OK\r\nContent-Length: 14\r\nConnection: close\r\n\r\n{\"ok\":\"hello\"}",
    )
    .await;
    let response = reqwest::Client::new()
        .get(url)
        .send()
        .await
        .expect("test server answered");
    let value = read_json(response, 64)
        .await
        .expect("valid JSON at the cap");
    assert_eq!(value["ok"], "hello");
}

#[tokio::test]
async fn an_unreferenced_image_target_is_refused_before_any_fetch() {
    let target = "https://files.test/not-in-database.png";
    let query = ImageQuery {
        url: target.to_owned(),
    };
    let headers = HeaderMap::new();
    let fetched = Arc::new(AtomicBool::new(false));
    let fetched_flag = Arc::clone(&fetched);
    let response = proxy_image(
        &query,
        &headers,
        |_, requested| async move {
            assert_eq!(requested, target);
            false
        },
        move |_, _| {
            fetched_flag.store(true, Ordering::SeqCst);
            async { FetchedImage::BadGateway }
        },
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert!(
        !fetched.load(Ordering::SeqCst),
        "a refused URL must not reach the upstream fetch"
    );
}

#[tokio::test]
async fn an_allowed_image_keeps_the_proxy_headers_and_sniffs_a_raster_body() {
    let body = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2];
    let upstream = body.clone();
    let query = ImageQuery {
        url: "https://files.test/allowed.png".to_owned(),
    };
    let response = proxy_image(
        &query,
        &HeaderMap::new(),
        |_, _| async { true },
        move |_, _| {
            let upstream = upstream.clone();
            async move {
                FetchedImage::Found {
                    content_type: None,
                    body: upstream,
                }
            }
        },
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("image/png"),
        "a raster body is sniffed when the upstream sends no media type"
    );
    assert_eq!(
        response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("public, max-age=86400, stale-while-revalidate=604800")
    );
    assert_eq!(
        response
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|value| value.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_SECURITY_POLICY)
            .and_then(|value| value.to_str().ok()),
        Some("default-src 'none'")
    );
    let bytes = to_bytes(response.into_body(), 1024)
        .await
        .expect("relayed body");
    assert_eq!(bytes.as_ref(), body.as_slice());
}

#[tokio::test]
async fn image_validation_runs_before_the_allowlist_check_and_fetch() {
    let checked = Arc::new(AtomicBool::new(false));
    let checked_flag = Arc::clone(&checked);
    let query = ImageQuery {
        url: "https://127.0.0.1/secret.png".to_owned(),
    };
    let response = proxy_image(
        &query,
        &HeaderMap::new(),
        move |_, _| {
            checked_flag.store(true, Ordering::SeqCst);
            async { true }
        },
        |_, _| async { panic!("an SSRF target must never reach the upstream fetch") },
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(
        !checked.load(Ordering::SeqCst),
        "the public https validation must run before the allowlist lookup"
    );
}

#[test]
fn image_targets_are_bounded_and_the_reference_check_encodes_its_url() {
    let base = "https://files.test/";
    let at_limit = format!("{base}{}", "a".repeat(MAX_IMAGE_URL_BYTES - base.len()));
    assert!(valid_image_target(&at_limit).is_some());
    let over_limit = format!("{base}{}", "a".repeat(MAX_IMAGE_URL_BYTES - base.len() + 1));
    assert!(valid_image_target(&over_limit).is_none());
    assert_eq!(
        referenced_check_path("https://files.test/a b?x=1"),
        "/api/v1/nodus/media/referenced?url=https%3A%2F%2Ffiles.test%2Fa%20b%3Fx%3D1"
    );
}

#[tokio::test]
async fn allowlist_decisions_are_cached_with_ttl_and_a_bounded_size() {
    let now = Instant::now();
    let ttl_url = "https://files.test/cache/ttl";
    image_reference_cache_put_until(ttl_url, true, now + IMAGE_REFERENCE_TTL);
    assert_eq!(image_reference_cache_get_at(ttl_url, now), Some(true));
    assert_eq!(
        image_reference_cache_get_at(ttl_url, now + IMAGE_REFERENCE_TTL),
        None,
        "an entry expires once its ttl passes"
    );
    assert_eq!(
        image_reference_cache_get(ttl_url),
        None,
        "an expired entry is removed"
    );

    let allowed_url = "https://files.test/cache/allowed";
    image_reference_cache_put(allowed_url, true);
    assert!(
        referenced_image_allowed(&HeaderMap::new(), allowed_url).await,
        "a cached allow decision is reused without asking the backend"
    );
    let denied_url = "https://files.test/cache/denied";
    image_reference_cache_put(denied_url, false);
    assert!(
        !referenced_image_allowed(&HeaderMap::new(), denied_url).await,
        "a cached denial is reused without asking the backend"
    );

    let mut cache = HashMap::new();
    let decision = ImageReferenceDecision {
        allowed: true,
        expires_at: now + IMAGE_REFERENCE_TTL,
    };
    for index in 0..IMAGE_REFERENCE_CACHE_MAX {
        image_reference_cache_insert(&mut cache, format!("https://files.test/{index}"), decision);
    }
    assert_eq!(cache.len(), IMAGE_REFERENCE_CACHE_MAX);
    image_reference_cache_insert(
        &mut cache,
        "https://files.test/overflow".to_owned(),
        decision,
    );
    assert_eq!(
        cache.len(),
        1,
        "a full cache clears before inserting the new decision"
    );
    assert!(cache.contains_key("https://files.test/overflow"));
}
