use super::*;

fn endpoint(host: &str, scheme: &'static str) -> Endpoint {
    Endpoint {
        host: host.to_owned(),
        scheme,
    }
}

#[test]
fn bare_host_is_canonical_https() {
    assert_eq!(
        normalise_host("mastodon.social").unwrap(),
        endpoint("mastodon.social", "https")
    );
    assert_eq!(
        normalise_host("  Mastodon.Social/  ").unwrap(),
        endpoint("mastodon.social", "https")
    );
}

#[test]
fn https_url_loses_its_scheme_and_slash_but_not_its_host() {
    assert_eq!(
        normalise_host("https://mastodon.social/").unwrap(),
        endpoint("mastodon.social", "https")
    );
}

#[test]
fn loopback_defaults_to_http_and_keeps_a_non_default_port() {
    assert_eq!(
        normalise_host("localhost:3000").unwrap(),
        endpoint("localhost:3000", "http")
    );
    assert_eq!(
        normalise_host("http://localhost:3000").unwrap(),
        endpoint("localhost:3000", "http")
    );
    assert_eq!(
        normalise_host("http://127.0.0.1:8080/").unwrap(),
        endpoint("127.0.0.1:8080", "http")
    );
    assert_eq!(
        normalise_host("http://[::1]:8080").unwrap(),
        endpoint("[::1]:8080", "http")
    );
}

#[test]
fn loopback_may_explicitly_ask_for_https() {
    assert_eq!(
        normalise_host("https://localhost:3443").unwrap(),
        endpoint("localhost:3443", "https")
    );
}

#[test]
fn default_ports_are_dropped() {
    assert_eq!(
        normalise_host("https://mastodon.social:443").unwrap(),
        endpoint("mastodon.social", "https")
    );
    assert_eq!(
        normalise_host("localhost:80").unwrap(),
        endpoint("localhost", "http")
    );
}

#[test]
fn remote_plain_http_is_refused() {
    let error = normalise_host("http://mastodon.social").unwrap_err();
    assert!(error.contains("https://"), "{error}");
}

#[test]
fn non_http_schemes_are_refused() {
    assert!(normalise_host("ftp://mastodon.social").is_err());
    assert!(normalise_host("javascript:alert(1)").is_err());
}

#[test]
fn paths_queries_and_credentials_are_refused() {
    assert!(normalise_host("https://mastodon.social/about").is_err());
    assert!(normalise_host("mastodon.social/about").is_err());
    assert!(normalise_host("https://mastodon.social/?query").is_err());
    assert!(normalise_host("https://user:pass@mastodon.social").is_err());
}

#[test]
fn empty_and_malformed_hosts_are_refused() {
    assert!(normalise_host("").is_err());
    assert!(normalise_host("   ").is_err());
    assert!(normalise_host("mastodon.social:notaport").is_err());
}
