//! What an account address in a route names, and how a cached account answers it.
//!
//! A profile link is written by the site as a handle path (`/@name` or `/@name@server`),
//! which the router rewrites to the canonical `/accounts/{host}/{name}` route segment the
//! profile screen resolves, while the instance's API addresses an account by the id it
//! minted. Passing the address's `{host}/{name}` segment through to
//! `/api/v1/accounts/{id}/style_public` percent-encodes the slash and asks for an account
//! called `host/name`, which no instance answers. The address is therefore read here first:
//! an id-shaped segment is already the id, and a handle waits for the profile screen's
//! resolution to put the account in the SDK store.

use nodus_route::route::looks_like_id;

/// What the segment after `/accounts/` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum AccountAddress {
    /// The active instance's own numbering, which needs no lookup.
    Id(String),
    /// A handle: `host` is the instance that owns the account and `name` the name there.
    Handle { host: String, name: String },
}

/// Reads a `Route::Account` segment as the account it names.
///
/// A bare segment is a name on the active instance, so without a session it names nothing
/// here; a bare id still names the active instance's own numbering and needs no session.
pub(super) fn account_address(segment: &str, active_host: Option<&str>) -> Option<AccountAddress> {
    let segment = segment.trim();
    if segment.is_empty() {
        return None;
    }
    if let Some((host, name)) = segment.split_once('/') {
        let host = host.trim();
        let name = name.trim().trim_start_matches('@');
        if host.is_empty() || name.is_empty() {
            return None;
        }
        let on_active = active_host.is_some_and(|mine| mine.trim().eq_ignore_ascii_case(host));
        if on_active && looks_like_id(name) {
            return Some(AccountAddress::Id(name.to_owned()));
        }
        return Some(AccountAddress::Handle {
            host: host.to_owned(),
            name: name.to_owned(),
        });
    }
    if looks_like_id(segment) {
        return Some(AccountAddress::Id(segment.to_owned()));
    }
    let name = segment.trim_start_matches('@');
    let host = active_host?.trim();
    if name.is_empty() || host.is_empty() {
        return None;
    }
    Some(AccountAddress::Handle {
        host: host.to_owned(),
        name: name.to_owned(),
    })
}

/// Whether an account's `acct` is the handle an address names.
///
/// A local account carries no host in its `acct` (`ada`), so it can only answer an address
/// whose host is the active instance; a remote account carries its own host and matches
/// there wherever the reader is signed in. Case is not part of a handle on either side.
pub(super) fn matches_address(
    acct: &str,
    host: &str,
    name: &str,
    active_host: Option<&str>,
) -> bool {
    let acct = acct.trim().trim_start_matches('@').to_lowercase();
    let host = host.trim().to_lowercase();
    let name = name.trim().trim_start_matches('@').to_lowercase();
    if let Some((acct_name, acct_host)) = acct.split_once('@') {
        return acct_name == name && acct_host.trim() == host;
    }
    acct == name && active_host.is_some_and(|mine| mine.trim().to_lowercase() == host)
}
