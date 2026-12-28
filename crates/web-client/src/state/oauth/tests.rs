use url::Url;

use super::{
    ADMIN_SCOPES, Purpose, SCOPES, authorize_url, normalise_host, safe_return_to, scopes_for,
};

#[test]
fn admin_purpose_maps_to_admin_scopes() {
    assert_eq!(scopes_for(Purpose::SignIn), SCOPES);
    assert_eq!(scopes_for(Purpose::Admin), ADMIN_SCOPES);
    assert!(scopes_for(Purpose::Admin).contains("admin:read"));
    assert!(scopes_for(Purpose::Admin).contains("admin:write"));
}

#[test]
fn sign_in_scopes_include_push() {
    let requested = scopes_for(Purpose::SignIn);
    for wanted in ["read", "write", "follow", "push"] {
        assert!(
            requested.split(' ').any(|name| name == wanted),
            "{wanted} missing from {requested}"
        );
    }
}

#[test]
fn push_upgrade_requests_the_standard_scopes_including_push() {
    let requested = scopes_for(Purpose::PushUpgrade);
    assert_eq!(requested, SCOPES);
    assert!(
        requested.split(' ').any(|name| name == "push"),
        "{requested}"
    );
}

#[test]
fn the_push_upgrade_purpose_round_trips_its_storage_spelling() {
    assert_eq!(Purpose::parse("push-upgrade"), Some(Purpose::PushUpgrade));
    assert_eq!(Purpose::PushUpgrade.as_str(), "push-upgrade");
    assert_eq!(Purpose::parse("unknown"), None);
}

#[test]
fn authorize_url_carries_admin_scopes_for_admin_purpose() {
    let endpoint = normalise_host("mastodon.example").unwrap();
    let url = authorize_url(
        &endpoint,
        "client-id",
        "https://nodus.example/oauth/callback",
        "challenge",
        "state",
        scopes_for(Purpose::Admin),
        None,
        Some("alice"),
    )
    .unwrap();
    assert_eq!(query_scope(&url).as_deref(), Some(ADMIN_SCOPES));
    assert_eq!(query_param(&url, "login_hint").as_deref(), Some("alice"));
}

#[test]
fn authorize_url_carries_the_push_scope_for_an_upgrade() {
    let endpoint = normalise_host("mastodon.example").unwrap();
    let url = authorize_url(
        &endpoint,
        "client-id",
        "https://nodus.example/oauth/callback",
        "challenge",
        "state",
        scopes_for(Purpose::PushUpgrade),
        Some("login"),
        None,
    )
    .unwrap();
    assert_eq!(query_scope(&url).as_deref(), Some(SCOPES));
    assert_eq!(query_param(&url, "prompt").as_deref(), Some("login"));
}

#[test]
fn return_targets_stay_inside_the_app() {
    assert!(safe_return_to("/settings/notifications"));
    assert!(!safe_return_to(""));
    assert!(!safe_return_to("//evil.example/settings"));
    assert!(!safe_return_to("https://evil.example/settings"));
}

fn query_scope(url: &str) -> Option<String> {
    query_param(url, "scope")
}

fn query_param(url: &str, name: &str) -> Option<String> {
    let parsed = Url::parse(url).unwrap();
    parsed
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}
