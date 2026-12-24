//! In-app addresses for other people's pages.
//!
//! Profile and status links use the handle form readers already know from Mastodon:
//! `/@name` and `/@name/{id}` for an account on the instance bare paths resolve against,
//! and `/@name@server` and `/@name@server/{id}` for one anywhere else. The browser router and
//! the server both read that form and resolve it to the canonical record, so the link stays
//! on this origin instead of sending the reader to the account's own server.
//!
//! A bare handle is only safe for an account that belongs to the instance bare paths resolve
//! against: the signed-in session's host when there is one, and the Nodus host itself when
//! the reader is signed out. An account served by any other instance (the source instance a
//! public page was read from, or the Nodus host while the session is on another one)
//! therefore needs that instance in the path. The same rule applies to an explicit
//! `name@host` handle: a host equal to the resolving instance can be written bare, any other
//! host must stay on the handle.
//!
//! [`LinkHosts`] is the one implementation of that rule. The browser and server paints put
//! it in scope with [`provide_links`], so components such as cards, quote links and account
//! rows cannot disagree about an address. Hand-painted server code that has no component
//! context calls the methods on the explicit value instead.

use leptos::prelude::*;

/// The fragment that lands a thread on its reply composer.
pub const REPLY_HASH: &str = "reply";

/// The hosts that decide whether a handle link can be bare.
///
/// `web_host` is the Nodus instance serving this web app (the `public_host` meta value on
/// the browser or `NODUS_INSTANCE_HOST` on the server). `session_host` is the instance the
/// reader is signed in on, when there is one: a signed-in browser and a signed-in server
/// page both resolve a bare `/@name` there, so it is also where that paint's account data
/// comes from. `source_host` is the instance the account data came from otherwise: the
/// shared page's host for an unsigned public page, the Nodus host when nothing else names
/// one.
///
/// A bare `acct` belongs to `source_host`; an explicit `acct` host is the owner unless it
/// equals the host bare paths resolve against, which is `session_host` when there is one and
/// `web_host` otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkHosts {
    web: Option<String>,
    session: Option<String>,
    source: Option<String>,
}

impl LinkHosts {
    /// Builds the rule inputs for an unsigned paint: the Nodus host, and the instance the
    /// account data was read from when it is another one.
    #[must_use]
    pub fn new(web_host: Option<&str>, source_host: Option<&str>) -> Self {
        Self {
            web: clean_host(web_host),
            session: None,
            source: clean_host(source_host),
        }
    }

    /// The inputs for a paint whose traffic goes through `session_host` when signed in,
    /// and through the deployment host otherwise.
    #[must_use]
    pub fn for_session(web_host: Option<&str>, session_host: Option<&str>) -> Self {
        let web = clean_host(web_host);
        let session = clean_host(session_host);
        let source = session.clone().or_else(|| web.clone());
        Self {
            web,
            session,
            source,
        }
    }

    /// The Nodus host instance that serves the app, when known.
    #[must_use]
    pub fn web_host(&self) -> Option<&str> {
        self.web.as_deref()
    }

    /// The instance the account data came from, when known.
    #[must_use]
    pub fn source_host(&self) -> Option<&str> {
        self.source.as_deref()
    }

    /// The instance a bare `/@name` resolves against in this paint: the session's host when
    /// the reader is signed in, the Nodus host when they are not.
    fn bare_host(&self) -> Option<&str> {
        self.session.as_deref().or(self.web.as_deref())
    }

    /// The in-app profile path for an account handle.
    ///
    /// `acct` is what the instance returns: a bare `name` for an account local to the
    /// source instance and `name@server` for one elsewhere. A leading `@` is decoration,
    /// not part of the handle.
    #[must_use]
    pub fn account_path(&self, acct: &str) -> String {
        let (name, host) = self.split_handle(acct);
        let mut path = String::from("/@");
        path.push_str(&encode_segment(name));
        if let Some(host) = host {
            path.push('@');
            path.push_str(&encode_segment(&host));
        }
        path
    }

    /// The in-app path for a status: `/@name@host/{id}` for an author on another instance and
    /// `/@name/{id}` for one the host a bare handle resolves against owns.
    ///
    /// When `acct` is empty or names no usable account, the status's own permalink `url`
    /// supplies the instance for the legacy `/status/{host}/{id}` fallback, or
    /// `/status/{id}` when that is unknown too.
    #[must_use]
    pub fn status_path(&self, acct: &str, id: &str, url: Option<&str>) -> String {
        let id = encode_segment(id.trim());
        let acct = acct.trim().trim_start_matches('@');
        let raw_name = acct
            .split_once('@')
            .map_or(acct.trim(), |(name, _)| name.trim());
        if !raw_name.is_empty() {
            let (name, host) = self.split_handle(acct);
            let mut path = String::from("/@");
            path.push_str(&encode_segment(name));
            if let Some(host) = host {
                path.push('@');
                path.push_str(&encode_segment(&host));
            }
            path.push('/');
            path.push_str(&id);
            return path;
        }
        match url.and_then(host_of_url).or(self.source.as_deref()) {
            Some(host) => format!("/status/{}/{id}", encode_segment(host)),
            None => format!("/status/{id}"),
        }
    }

    /// The name and the host that must appear in the path, if any.
    fn split_handle<'a>(&self, acct: &'a str) -> (&'a str, Option<String>) {
        let acct = acct.trim().trim_start_matches('@');
        let (name, explicit_host) = match acct.split_once('@') {
            Some((name, host)) => (name.trim(), clean_host(Some(host))),
            None => (acct.trim(), None),
        };
        let owner = explicit_host.or_else(|| self.source.clone());
        let host = owner.filter(|host| {
            !self
                .bare_host()
                .is_some_and(|resolves| same_host(resolves, host))
        });
        (name, host)
    }
}

/// The link hosts in scope, or the empty legacy rule when no paint provided any.
#[must_use]
pub fn hosts() -> LinkHosts {
    use_context::<LinkHosts>().unwrap_or_default()
}

/// Put the link hosts in scope for the component tree below.
///
/// A context rather than a prop because cards, quotes, body mentions and account rows are
/// nested many levels deep and both paints must resolve the same address from the same
/// values. The server provides it from the request's session and deployment host; the
/// browser provides the same host and its live session.
pub fn provide_links(hosts: LinkHosts) {
    provide_context(hosts);
}

/// The in-app profile path for an account handle, using the hosts in scope.
///
/// `acct` is what the instance returns: `name` for an account on the reading instance and
/// `name@server` for one elsewhere. A leading `@` is decoration, not part of the handle.
#[must_use]
pub fn account_path(acct: &str) -> String {
    hosts().account_path(acct)
}

/// The in-app profile path for `acct`, qualifying a bare name with the explicit source
/// host unless that host is the one bare paths resolve against in this paint.
///
/// The explicit host is used only when `acct` does not already name its own server. A local
/// account has no host in its `acct`, so a caller that knows which instance the page came
/// from can hand that in; the resolving instance still decides whether the link can be bare.
#[must_use]
pub fn account_path_for(acct: &str, source_host: Option<&str>) -> String {
    let mut hosts = hosts();
    if let Some(host) = clean_host(source_host) {
        hosts.source = Some(host);
    }
    hosts.account_path(acct)
}

/// The in-app path for a status, using the hosts in scope.
///
/// `acct` is the author's handle as the instance returns it: a bare `name` for an account
/// on the reading instance and `name@server` for one elsewhere. A leading `@` is decoration,
/// not part of the handle.
#[must_use]
pub fn status_path(acct: &str, id: &str, url: Option<&str>) -> String {
    hosts().status_path(acct, id, url)
}

/// The in-app status path for `acct`, qualifying a bare name with `source_host` unless it is
/// the instance bare paths resolve against in this paint.
#[must_use]
pub fn status_path_for(
    acct: &str,
    id: &str,
    source_host: Option<&str>,
    url: Option<&str>,
) -> String {
    let mut hosts = hosts();
    if let Some(host) = clean_host(source_host) {
        hosts.source = Some(host);
    }
    hosts.status_path(acct, id, url)
}

/// Whether two instance spellings name the same host, ignoring case, a scheme, a path and a
/// transport port.
#[must_use]
pub fn same_host(left: &str, right: &str) -> bool {
    match (host_key(left), host_key(right)) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

fn clean_host(host: Option<&str>) -> Option<String> {
    let host = host?.trim();
    let host = host.trim_start_matches('@');
    let host = host.split_once("://").map_or(host, |(_, rest)| rest);
    let host = host.split(['/', '?', '#']).next().unwrap_or(host);
    let host = host.trim().trim_end_matches('/');
    (!host.is_empty()).then(|| host.to_owned())
}

fn host_key(host: &str) -> Option<String> {
    let host = clean_host(Some(host))?;
    let host = match host.rsplit_once(':') {
        Some((name, port))
            if !name.is_empty()
                && !name.contains(':')
                && !port.is_empty()
                && port.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            name.to_owned()
        }
        _ => host,
    };
    Some(host.to_ascii_lowercase())
}

/// The instance an absolute `url` names: `https://example.social/@ada/1` -> `example.social`.
fn host_of_url(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .trim();
    (!host.is_empty()).then_some(host)
}

/// Percent-encodes only the bytes a path segment cannot carry, keeping the `@` and the
/// letters, digits and punctuation a handle or domain is written with readable.
fn encode_segment(value: &str) -> String {
    use std::fmt::Write as _;

    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'.'
            | b'_'
            | b'~'
            | b'!'
            | b'$'
            | b'&'
            | b'\''
            | b'('
            | b')'
            | b'*'
            | b'+'
            | b','
            | b';'
            | b'='
            | b':'
            | b'@' => encoded.push(char::from(byte)),
            _ => {
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use leptos::prelude::Owner;

    use super::{
        LinkHosts, account_path, account_path_for, provide_links, status_path, status_path_for,
    };

    #[test]
    fn local_and_remote_handles_become_mastodon_paths() {
        assert_eq!(account_path("ada"), "/@ada");
        assert_eq!(
            account_path("gargron@mastodon.social"),
            "/@gargron@mastodon.social"
        );
    }

    #[test]
    fn a_leading_at_is_not_part_of_the_path() {
        assert_eq!(account_path("@ada"), "/@ada");
        assert_eq!(
            account_path("  @gargron@mastodon.social  "),
            "/@gargron@mastodon.social"
        );
        assert_eq!(account_path("ada@"), "/@ada");
    }

    #[test]
    fn only_bytes_a_path_segment_cannot_carry_are_encoded() {
        assert_eq!(
            account_path("ada lovelace@example.social"),
            "/@ada%20lovelace@example.social"
        );
        assert_eq!(account_path("a/b@example.social"), "/@a%2Fb@example.social");
        assert_eq!(
            account_path("a?b#c%25@example.social"),
            "/@a%3Fb%23c%2525@example.social"
        );
        assert_eq!(
            account_path("café@example.social"),
            "/@caf%C3%A9@example.social"
        );
    }

    #[test]
    fn a_status_uses_the_authors_handle_and_keeps_a_legacy_fallback() {
        assert_eq!(
            status_path("bob@remote.example", "119", None),
            "/@bob@remote.example/119"
        );
        assert_eq!(
            status_path("bob", "119", Some("https://local.example/@bob/119")),
            "/@bob/119"
        );
        assert_eq!(status_path("bob", "119", None), "/@bob/119");
        assert_eq!(
            status_path("", "119", Some("https://remote.example/@bob/119")),
            "/status/remote.example/119"
        );
        assert_eq!(status_path("", "119", None), "/status/119");
    }

    #[test]
    fn a_status_handle_and_id_are_encoded_as_path_segments() {
        assert_eq!(
            status_path("ada lovelace@example.social", "1/2", None),
            "/@ada%20lovelace@example.social/1%2F2"
        );
    }

    #[test]
    fn a_status_on_a_public_page_qualifies_only_a_bare_name() {
        assert_eq!(
            status_path_for("ada", "119", Some("local.example"), None),
            "/@ada@local.example/119"
        );
        assert_eq!(
            status_path_for("bob@other.example", "119", Some("local.example"), None),
            "/@bob@other.example/119"
        );
        assert_eq!(status_path_for("ada", "119", Some("  "), None), "/@ada/119");
    }

    #[test]
    fn a_host_qualifies_only_a_bare_name() {
        assert_eq!(
            account_path_for("ada", Some("nodus.test")),
            "/@ada@nodus.test"
        );
        assert_eq!(
            account_path_for("bob@other.test", Some("nodus.test")),
            "/@bob@other.test"
        );
        assert_eq!(account_path_for("ada", Some("  ")), "/@ada");
        assert_eq!(account_path_for("ada", None), "/@ada");
    }

    #[test]
    fn host_accounts_stay_bare_when_the_session_is_on_the_web_host() {
        let hosts = LinkHosts::for_session(Some("nodus.test"), Some("nodus.test"));
        assert_eq!(hosts.account_path("ada"), "/@ada");
        assert_eq!(hosts.account_path("ada@NODUS.test"), "/@ada");
        assert_eq!(hosts.account_path("bob@remote.test"), "/@bob@remote.test");
        assert_eq!(hosts.status_path("ada", "10", None), "/@ada/10");
        assert_eq!(hosts.status_path("ada@nodus.test", "10", None), "/@ada/10");
        assert_eq!(
            hosts.status_path("bob@remote.test", "10", None),
            "/@bob@remote.test/10"
        );
    }

    #[test]
    fn signed_out_links_use_the_host_instance_for_bare_accounts() {
        let hosts = LinkHosts::for_session(Some("nodus.test"), None);
        assert_eq!(hosts.account_path("ada"), "/@ada");
        assert_eq!(hosts.account_path("ada@nodus.test"), "/@ada");
        assert_eq!(hosts.account_path("bob@remote.test"), "/@bob@remote.test");
        assert_eq!(hosts.status_path("ada", "10", None), "/@ada/10");
    }

    #[test]
    fn a_remote_session_writes_its_own_accounts_bare_and_qualifies_the_web_host() {
        let hosts = LinkHosts::for_session(Some("nodus.test"), Some("remote.test"));
        assert_eq!(hosts.account_path("ada"), "/@ada");
        assert_eq!(hosts.status_path("ada", "10", None), "/@ada/10");
        assert_eq!(hosts.account_path("ada@remote.test"), "/@ada");
        assert_eq!(hosts.status_path("ada@remote.test", "10", None), "/@ada/10");
        assert_eq!(hosts.account_path("ada@nodus.test"), "/@ada@nodus.test");
        assert_eq!(
            hosts.status_path("ada@nodus.test", "10", None),
            "/@ada@nodus.test/10"
        );
        assert_eq!(hosts.account_path("bob@other.test"), "/@bob@other.test");
    }

    #[test]
    fn a_public_page_from_another_instance_qualifies_every_account_of_it() {
        // No session: a bare path resolves at this deployment, so an account the shared page
        // was read from another instance has to keep that instance in its path.
        let hosts = LinkHosts::new(Some("nodus.test"), Some("remote.test"));
        assert_eq!(hosts.account_path("ada"), "/@ada@remote.test");
        assert_eq!(hosts.account_path("ada@remote.test"), "/@ada@remote.test");
        assert_eq!(hosts.account_path("ada@nodus.test"), "/@ada");
        assert_eq!(hosts.account_path("bob@other.test"), "/@bob@other.test");
        assert_eq!(hosts.status_path("ada", "10", None), "/@ada@remote.test/10");
    }

    #[test]
    fn host_comparison_ignores_port_case_and_scheme() {
        let hosts = LinkHosts::for_session(Some("https://Nodus.test:18443/"), Some("nodus.test"));
        assert_eq!(hosts.account_path("ada"), "/@ada");
        assert_eq!(hosts.account_path("ada@nodus.test"), "/@ada");
        let remote = LinkHosts::for_session(Some("nodus.test"), Some("remote.test:8443"));
        assert_eq!(remote.account_path("ada"), "/@ada");
        assert_eq!(remote.account_path("ada@REMOTE.test:8443"), "/@ada");
        assert_eq!(remote.account_path("ada@nodus.test"), "/@ada@nodus.test");
    }

    #[test]
    fn the_provided_context_drives_the_free_functions() {
        Owner::new().with(|| {
            provide_links(LinkHosts::for_session(
                Some("nodus.test"),
                Some("remote.test"),
            ));
            assert_eq!(account_path("ada"), "/@ada");
            assert_eq!(account_path("ada@nodus.test"), "/@ada@nodus.test");
            assert_eq!(status_path("ada", "7", None), "/@ada/7");
            assert_eq!(
                status_path("ada@nodus.test", "7", None),
                "/@ada@nodus.test/7"
            );
        });
    }
}
