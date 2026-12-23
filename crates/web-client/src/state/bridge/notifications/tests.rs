//! The notification routes are addressed to the account's own instance, not to this page.

use nodus_mastodon::Instance;

use super::*;

/// The transport of an account whose token belongs to `base`.
fn transport(base: &str) -> BrowserInstance {
    BrowserInstance::new(
        &Instance::parse(base).expect("a valid instance"),
        "secret-token",
    )
}

#[test]
fn the_list_url_is_on_the_accounts_instance() {
    // The page is served by the Nodus origin: the list belongs to the server whose token it
    // is asked with, or that server's rows are never reached and this one answers 401.
    let url = list_url(&transport("https://mastodon.luxuride.eu"), None)
        .expect("the list endpoint resolves against the account's instance");
    assert_eq!(
        url.as_str(),
        "https://mastodon.luxuride.eu/api/v1/notifications?limit=40"
    );
}

#[test]
fn a_cursor_is_one_max_id_query_value() {
    let url = list_url(&transport("https://mastodon.luxuride.eu"), Some("123"))
        .expect("the list endpoint resolves against the account's instance");
    let query: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    assert_eq!(
        query,
        vec![
            ("limit".to_owned(), "40".to_owned()),
            ("max_id".to_owned(), "123".to_owned()),
        ]
    );
}

#[test]
fn an_instance_served_under_a_path_keeps_it() {
    let url = list_url(&transport("https://other.example/sub/"), None)
        .expect("the list endpoint resolves against the account's instance");
    assert_eq!(
        url.as_str(),
        "https://other.example/sub/api/v1/notifications?limit=40"
    );
}

#[test]
fn a_loopback_instance_keeps_its_own_port() {
    // A different port is a different origin, so the dev deployment's instance is no more
    // the page's origin than a remote host is.
    let url = list_url(&transport("http://127.0.0.1:3000"), Some("7"))
        .expect("the list endpoint resolves against the account's instance");
    assert_eq!(
        url.as_str(),
        "http://127.0.0.1:3000/api/v1/notifications?limit=40&max_id=7"
    );
}

#[test]
fn the_clear_url_is_on_the_accounts_instance() {
    let url = route_url(
        &transport("https://mastodon.luxuride.eu"),
        &["api", "v1", "notifications", "clear"],
    )
    .expect("the clear endpoint resolves against the account's instance");
    assert_eq!(
        url.as_str(),
        "https://mastodon.luxuride.eu/api/v1/notifications/clear"
    );
}

#[test]
fn a_notification_id_cannot_add_a_path_or_a_query() {
    let url = route_url(
        &transport("https://mastodon.luxuride.eu"),
        &["api", "v1", "notifications", "../admin?x"],
    )
    .expect("the read mark resolves against the account's instance");
    assert_eq!(
        url.as_str(),
        "https://mastodon.luxuride.eu/api/v1/notifications/..%2Fadmin%3Fx"
    );
}

#[test]
fn the_appeal_url_is_on_the_accounts_instance() {
    let url = route_url(
        &transport("https://mastodon.luxuride.eu"),
        &["api", "v1", "appeals"],
    )
    .expect("the appeal endpoint resolves against the account's instance");
    assert_eq!(url.as_str(), "https://mastodon.luxuride.eu/api/v1/appeals");
}
