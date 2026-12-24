//! Where an account lives, and the address that says so.
//!
//! An id is only meaningful on the instance that minted it. Mastodon numbers its accounts
//! and nodus uses ULIDs, so `/accounts/1234` and `/accounts/01M7…` are not addresses: they
//! are "some instance's account 1234" with the instance left out. The canonical server
//! forms therefore carry the host, exactly as the ActivityPub forms do
//! (`/accounts/{host}/{name}`, `/status/{host}/{id}`), while links readers see use the
//! Mastodon handle form (`/@name`, `/@name@server`, `/@name/{id}` and `/@name@server/{id}`,
//! built by `nodus_ui::links`). Both the browser router and the server rewrite the handle
//! form to the canonical address for the read.
//!
//! The helpers here read the host and name out of those handles: the host comes from the
//! `acct` when the account names one, and from the caller's own instance when it does not.

/// The instance an `acct` names: `user@example.social` → `example.social`.
///
/// `None` for a local account, because a bare `user` says "here" and only the caller knows
/// where "here" is.
pub fn host_of_acct(acct: &str) -> Option<&str> {
    acct.split_once('@')
        .map(|(_, host)| host.trim())
        .filter(|host| !host.is_empty())
}

/// The name part of an `acct`: `user@host` → `user`.
///
/// Profiles are addressed by name, not by id: an id is the instance's private numbering,
/// while the name is what the reader can type, paste, and carry to another instance.
pub fn name_of_acct(acct: &str) -> &str {
    acct.split_once('@').map_or(acct, |(name, _)| name).trim()
}

/// The instance an absolute url names: `https://example.social/notes/1` → `example.social`.
///
/// Used where an account does not name its instance but its post does: a status fetched
/// from another instance carries that instance's url, and the id beside it belongs to the
/// same place.
pub fn host_of_url(url: &str) -> Option<&str> {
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

/// The in-app path for a status: `/@name@host/{id}` for a remote author and `/@name/{id}`
/// for a local one.
///
/// `acct` is the author's handle as the instance returns it: a bare `name` for an account
/// on this instance and `name@server` for one elsewhere. When `acct` is empty or names no
/// usable account, the status's own permalink `url` supplies the instance for the legacy
/// `/status/{host}/{id}` fallback, or `/status/{id}` when that is unknown too.
pub fn status_path(acct: &str, id: &str, url: Option<&str>) -> String {
    let id = encode_segment(id.trim());
    let acct = acct.trim().trim_start_matches('@');
    let (name, host) = match acct.split_once('@') {
        Some((name, host)) => (name.trim(), Some(host.trim())),
        None => (acct.trim(), None),
    };
    let host = host
        .map(|host| host.trim_start_matches('@'))
        .filter(|host| !host.is_empty());
    if !name.is_empty() {
        let mut path = String::from("/@");
        path.push_str(&encode_segment(name));
        if let Some(host) = host {
            path.push('@');
            path.push_str(&encode_segment(host));
        }
        path.push('/');
        path.push_str(&id);
        return path;
    }
    match url.and_then(host_of_url) {
        Some(host) => format!("/status/{}/{id}", encode_segment(host)),
        None => format!("/status/{id}"),
    }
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
    use super::{host_of_acct, host_of_url, status_path};

    #[test]
    fn an_acct_names_its_instance_only_when_it_has_one() {
        assert_eq!(host_of_acct("lux@mastodon.social"), Some("mastodon.social"));
        assert_eq!(host_of_acct("luxuride"), None);
        assert_eq!(host_of_acct("lux@"), None);
        assert_eq!(host_of_acct("lux@  "), None);
    }

    #[test]
    fn a_url_names_its_instance() {
        assert_eq!(
            host_of_url("https://mastodon.social/@lux/115"),
            Some("mastodon.social")
        );
        assert_eq!(host_of_url("https://baraag.net"), Some("baraag.net"));
        assert_eq!(
            host_of_url("https://example.social?x=1"),
            Some("example.social")
        );
        assert_eq!(host_of_url("not a url"), None);
        assert_eq!(host_of_url(""), None);
    }

    #[test]
    fn a_status_link_uses_the_authors_handle_and_keeps_a_legacy_fallback() {
        assert_eq!(
            status_path("lux@nodus.luxuride.eu", "01M7GK5K", None),
            "/@lux@nodus.luxuride.eu/01M7GK5K"
        );
        assert_eq!(
            status_path(
                "lux",
                "01M7GK5K",
                Some("https://nodus.luxuride.eu/@lux/01M7GK5K")
            ),
            "/@lux/01M7GK5K"
        );
        assert_eq!(
            status_path(
                "",
                "01M7GK5K",
                Some("https://nodus.luxuride.eu/@lux/01M7GK5K")
            ),
            "/status/nodus.luxuride.eu/01M7GK5K"
        );
        assert_eq!(status_path("", "01M7GK5K", None), "/status/01M7GK5K");
    }

    #[test]
    fn a_status_handle_and_id_are_encoded_as_path_segments() {
        assert_eq!(
            status_path("ada lovelace@example.social", "1/2", None),
            "/@ada%20lovelace@example.social/1%2F2"
        );
    }
}
