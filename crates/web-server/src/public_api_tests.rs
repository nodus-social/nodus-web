use super::{
    BodyReadError, Read, answers_for, context_answers_for, from_origin, host_of, host_valid,
    read_bounded, statuses_answer_for,
};
use axum::body::to_bytes;
use axum::http::StatusCode;
use serde_json::json;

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
fn a_stored_context_or_status_list_must_name_the_requested_host() {
    let context = |host: &str| {
        json!({
            "ancestors": [copied_post(host)],
            "descendants": []
        })
    };
    assert!(context_answers_for(
        &context("mastodon.test"),
        "mastodon.test"
    ));
    assert!(!context_answers_for(
        &context("nodus.test"),
        "mastodon.test"
    ));
    assert!(!context_answers_for(&json!({}), "mastodon.test"));

    let statuses = |host: &str| json!([copied_post(host)]);
    assert!(statuses_answer_for(
        &statuses("mastodon.test"),
        "mastodon.test"
    ));
    assert!(!statuses_answer_for(
        &statuses("nodus.test"),
        "mastodon.test"
    ));
    assert!(!statuses_answer_for(
        &json!({"error": "not a list"}),
        "mastodon.test"
    ));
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
