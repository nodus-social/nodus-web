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

#[cfg(test)]
mod tests {
    use super::host_of_acct;

    #[test]
    fn an_acct_names_its_instance_only_when_it_has_one() {
        assert_eq!(host_of_acct("lux@mastodon.social"), Some("mastodon.social"));
        assert_eq!(host_of_acct("luxuride"), None);
        assert_eq!(host_of_acct("lux@"), None);
        assert_eq!(host_of_acct("lux@  "), None);
    }
}
