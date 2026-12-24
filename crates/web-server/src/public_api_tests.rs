use super::{
    BodyReadError, Read, answers_for, context_from_origin, edges_from_origin, from_origin, host_of,
    host_valid, hydrated_account, hydrated_status, image_content_type, names_this_host,
    read_bounded, read_json, resolve_search_path, row_names_handle, searched_account_id,
    statuses_from_origin, stored_account_id, stored_lookup_path, valid_image_target,
};
use axum::body::to_bytes;
use axum::http::StatusCode;
use serde_json::json;

fn hydrated_post_without_quote() -> serde_json::Value {
    let account = json!({
        "id": "1",
        "acct": "alice@remote.example",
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
    let forwarded = hydrated_account(&json!({
        "id": "1",
        "acct": "alice@remote.example",
        "display_name": "Alice",
        "statuses_count": 42,
        "last_status_at": "2026-01-02T00:00:00Z",
        "bot": true,
        "locked": true,
        "discoverable": true,
        "indexable": false,
        "noindex": false,
        "moved_to": {"acct": "alice2@remote.example"},
        "alsoKnownAs": ["2"],
        "fields": [{"name": "Blog", "value": "https://example.test"}],
        "avatar_meta": {"original": {"width": 64, "height": 64}}
    }));
    assert_eq!(forwarded["display_name"], json!("Alice"));
    assert_eq!(forwarded["statuses_count"], json!(42));
    assert_eq!(forwarded["last_status_at"], json!("2026-01-02T00:00:00Z"));
    assert_eq!(forwarded["bot"], json!(true));
    assert_eq!(forwarded["locked"], json!(true));
    assert_eq!(forwarded["discoverable"], json!(true));
    assert_eq!(forwarded["indexable"], json!(false));
    assert_eq!(forwarded["noindex"], json!(false));
    assert_eq!(
        forwarded["moved_to"]["acct"],
        json!("alice2@remote.example")
    );
    assert_eq!(forwarded["also_known_as"], json!(["2"]));
    assert_eq!(forwarded["fields"][0]["name"], json!("Blog"));
    assert_eq!(forwarded["avatar_meta"]["original"]["width"], json!(64));

    let defaulted = hydrated_account(&json!({"id": "1", "acct": "alice@remote.example"}));
    assert_eq!(defaulted["statuses_count"], json!(0));
    assert_eq!(defaulted["bot"], json!(false));
    assert_eq!(defaulted["fields"], json!([]));
    assert_eq!(defaulted["also_known_as"], json!([]));
}

#[test]
fn hydration_forwards_status_members_and_media_when_the_origin_sends_them() {
    let account = json!({"id": "1", "acct": "alice@remote.example"});
    let post = json!({
        "id": "123",
        "published": "2026-01-01T00:00:00Z",
        "content": "<p>media</p>",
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
        "mentions": [{"id": "2", "acct": "bob@remote.example"}],
        "tags": [{"name": "rust", "url": "https://remote.example/tags/rust"}],
        "poll": {"id": "p1", "expires_at": null, "expired": false, "multiple": false, "votes_count": 1, "voters_count": 1, "voted": false, "own_votes": [], "options": [], "emojis": []},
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
    assert_eq!(forwarded["visibility"], json!("unlisted"));
    assert_eq!(forwarded["favourites_count"], json!(7));
    assert_eq!(forwarded["reblogs_count"], json!(3));
    assert_eq!(forwarded["favourited"], json!(true));
    assert_eq!(forwarded["reblogged"], json!(true));
    assert_eq!(forwarded["bookmarked"], json!(true));
    assert_eq!(forwarded["in_reply_to_id"], json!("120"));
    assert_eq!(forwarded["language"], json!("en"));
    assert_eq!(forwarded["edited_at"], json!("2026-01-02T00:00:00Z"));
    assert_eq!(forwarded["pinned"], json!(true));
    assert_eq!(
        forwarded["mentions"][0]["acct"],
        json!("bob@remote.example")
    );
    assert_eq!(forwarded["tags"][0]["name"], json!("rust"));
    assert_eq!(forwarded["poll"]["id"], json!("p1"));
    assert_eq!(forwarded["reblog"]["id"], json!("119"));
    assert_eq!(forwarded["media_attachments"][0]["id"], json!("m1"));
    assert_eq!(forwarded["media_attachments"][0]["sensitive"], json!(true));
    assert_eq!(
        forwarded["media_attachments"][0]["blurhash"],
        json!("LEHV6nWB2yk8pyo0adR*.7kCMdnj")
    );
    assert_eq!(forwarded["media_attachments"][0]["type"], json!("image"));

    let plain = hydrated_status(
        &json!({"id": "124", "published": "2026-01-01T00:00:00Z", "content": "<p>plain</p>"}),
        &account,
    );
    assert_eq!(plain["visibility"], json!("public"));
    assert_eq!(plain["favourites_count"], json!(0));
    assert_eq!(plain["reblogs_count"], json!(0));
    assert_eq!(plain["favourited"], json!(false));
    assert_eq!(plain["reblogged"], json!(false));
    assert_eq!(plain["bookmarked"], json!(false));
    assert_eq!(plain["reblog"], serde_json::Value::Null);
    assert_eq!(plain["in_reply_to_id"], serde_json::Value::Null);
    assert_eq!(plain["mentions"], json!([]));
    assert_eq!(plain["tags"], json!([]));
    assert_eq!(plain["poll"], serde_json::Value::Null);
}

#[test]
fn hydration_forwards_account_roles_and_defaults_them_empty() {
    let roles = json!([{
        "name": "18+",
        "color": "#ff0000",
        "icon_url": null,
        "description": "Adults only",
        "badge": true
    }]);
    let forwarded = hydrated_account(&json!({
        "id": "1",
        "acct": "alice@remote.example",
        "roles": roles
    }));
    assert_eq!(forwarded["roles"][0]["name"], json!("18+"));
    assert_eq!(forwarded["roles"][0]["badge"], json!(true));

    let defaulted = hydrated_account(&json!({
        "id": "1",
        "acct": "alice@remote.example"
    }));
    assert_eq!(defaulted["roles"], json!([]));
}

#[test]
fn hydration_forwards_a_quote_or_answers_null_and_forwards_account_emojis() {
    let without = hydrated_post_without_quote();
    assert_eq!(without["quote"], serde_json::Value::Null);
    assert_eq!(
        without["account"]["emojis"][0]["shortcode"],
        serde_json::json!("blob")
    );

    let account = json!({"id": "1", "acct": "alice@remote.example"});
    let with = hydrated_status(
        &json!({
            "id": "120",
            "published": "2026-01-01T00:00:00Z",
            "content": "<p>quoting</p>",
            "quote": {"id": "119", "content": "<p>quoted</p>"}
        }),
        &account,
    );
    assert_eq!(with["quote"]["id"], serde_json::json!("119"));
}

#[test]
fn hydration_forwards_preview_cards_and_reactions_and_defaults_them_empty() {
    let account = json!({"id": "1", "acct": "alice@remote.example"});
    let without = hydrated_status(
        &json!({
            "id": "121",
            "published": "2026-01-01T00:00:00Z",
            "content": "<p>plain</p>"
        }),
        &account,
    );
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
    assert_eq!(with["card"]["title"], serde_json::json!("A page"));
    assert_eq!(with["reactions"][0]["reaction"], serde_json::json!("👍"));
    assert_eq!(with["reactions"][0]["count"], serde_json::json!(2));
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
