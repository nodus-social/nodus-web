//! In-app addresses for other people's pages.
//!
//! Profile links use the handle form readers already know from Mastodon: `/@name` for an
//! account on this instance and `/@name@server` for one anywhere else. The browser router
//! and the server both read that form and resolve it to the canonical profile record, so the
//! link stays on this origin instead of sending the reader to the account's own server.

/// The in-app profile path for an account handle.
///
/// `acct` is what the instance returns: `name` for an account on the reading instance and
/// `name@server` for one elsewhere. A leading `@` is decoration, not part of the handle.
#[must_use]
pub fn account_path(acct: &str) -> String {
    account_path_for(acct, None)
}

/// The in-app profile path for `acct`, qualifying a bare name with `local_host`.
///
/// The host is used only when `acct` does not already name its own server. A local account
/// has no host in its `acct`, so a caller that knows which instance the page belongs to can
/// hand that in and get `/@name@server`; without it the path is the bare `/@name`.
#[must_use]
pub fn account_path_for(acct: &str, local_host: Option<&str>) -> String {
    let acct = acct.trim().trim_start_matches('@');
    let (name, host) = match acct.split_once('@') {
        Some((name, host)) => (name.trim(), Some(host.trim())),
        None => (acct.trim(), None),
    };
    let host = host
        .map(|host| host.trim_start_matches('@'))
        .filter(|host| !host.is_empty())
        .or_else(|| {
            local_host
                .map(|host| host.trim().trim_start_matches('@'))
                .filter(|host| !host.is_empty())
        });

    let mut path = String::from("/@");
    path.push_str(&encode_segment(name));
    if let Some(host) = host {
        path.push('@');
        path.push_str(&encode_segment(host));
    }
    path
}

/// The in-app path for a status: `/status/{host}/{id}`, or `/status/{id}` with no host.
///
/// The author's handle names their instance when it is remote; a local handle names none, so
/// the status's own permalink supplies the host when it carries one.
#[must_use]
pub fn status_path(acct: &str, id: &str, url: Option<&str>) -> String {
    let host = acct
        .split_once('@')
        .map(|(_, host)| host.trim())
        .filter(|host| !host.is_empty())
        .or_else(|| url.and_then(host_of_url));
    match host {
        Some(host) => format!("/status/{host}/{}", id.trim()),
        None => format!("/status/{}", id.trim()),
    }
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
    use super::{account_path, account_path_for, status_path};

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
    fn a_status_keeps_the_host_that_minted_its_id() {
        assert_eq!(
            status_path("bob@remote.example", "119", None),
            "/status/remote.example/119"
        );
        assert_eq!(
            status_path("bob", "119", Some("https://local.example/@bob/119")),
            "/status/local.example/119"
        );
        assert_eq!(status_path("bob", "119", None), "/status/119");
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
}
