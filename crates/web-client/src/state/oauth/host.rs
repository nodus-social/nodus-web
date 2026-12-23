//! Canonical instance addresses: the host and scheme every OAuth request is built from.

use url::Url;

/// A canonical instance address: the host (with a non-default port) and the scheme its
/// API is reached over.
///
/// The host is the whole identity shared by the session record, the admin grant and the
/// request builder. Keeping the scheme beside it means one parse decides both, rather
/// than the grant accepting a loopback address while the request builder quietly sends
/// it to `https://`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Endpoint {
    /// Canonical `host[:port]`, lower-cased, without a trailing slash or default port.
    pub(crate) host: String,
    /// `http` for a loopback instance, `https` for everything else.
    pub(crate) scheme: &'static str,
}

impl Endpoint {
    /// The absolute URL for `path`, which must begin with `/` (or be empty for the root).
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}://{}{}", self.scheme, self.host, path)
    }
}

/// Trims a pasted address down to a canonical [`Endpoint`].
///
/// This is a security boundary, not input polish: the result builds the URLs the code
/// and token travel to, so credentials, a path, `?`, `#` or whitespace are refused
/// rather than interpreted. A bare host is the common case; a full URL is accepted
/// because that is what people paste, and http is allowed only where the sdk allows it
/// — a loopback instance.
pub(crate) fn normalise_host(input: &str) -> Result<Endpoint, String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err("Enter your instance’s domain, for example mastodon.social.".to_owned());
    }
    if raw.contains("://") {
        endpoint_from_url(raw)
    } else {
        endpoint_from_bare_host(raw)
    }
}

/// Parses a bare `host`, `host:port`, `host/path` and reports why it cannot be used.
///
/// The sentinel scheme is `https` only so the `url` crate can find the host and port;
/// the effective scheme is chosen afterwards from the parsed host.
fn endpoint_from_bare_host(raw: &str) -> Result<Endpoint, String> {
    let parsed = Url::parse(&format!("https://{raw}")).map_err(|_| unusable(raw))?;
    reject_credentials_and_path(&parsed, raw)?;

    let scheme = if is_loopback(&parsed) {
        "http"
    } else {
        "https"
    };
    // Reparse under the effective scheme so the default port is dropped from the
    // canonical host (`localhost:80` becomes `localhost`, not `localhost:80`).
    let host = canonical_host(&parsed).ok_or_else(|| unusable(raw))?;
    let reparsed = Url::parse(&format!("{scheme}://{host}")).map_err(|_| unusable(raw))?;
    let host = canonical_host(&reparsed).ok_or_else(|| unusable(raw))?;
    Ok(Endpoint { host, scheme })
}

/// Parses a full URL, keeping an explicit `https` even for a loopback host.
fn endpoint_from_url(raw: &str) -> Result<Endpoint, String> {
    let url = Url::parse(raw).map_err(|_| unusable(raw))?;
    let scheme = match url.scheme() {
        "https" => "https",
        "http" if is_loopback(&url) => "http",
        "http" => {
            return Err(
                "Plain http is only supported for a local instance; use https:// for a \
                 remote domain."
                    .to_owned(),
            );
        }
        other => {
            return Err(format!(
                "“{other}://” addresses are not supported. Enter the instance’s domain, \
                 for example mastodon.social."
            ));
        }
    };
    reject_credentials_and_path(&url, raw)?;
    let host = canonical_host(&url).ok_or_else(|| unusable(raw))?;
    Ok(Endpoint { host, scheme })
}

/// Rejects anything that is not an instance root: credentials would end up in every
/// request URL, and a path or query silently points at a different resource.
fn reject_credentials_and_path(url: &Url, raw: &str) -> Result<(), String> {
    if !url.username().is_empty() || url.password().is_some() {
        return Err(unusable(raw));
    }
    if !matches!(url.path(), "" | "/") {
        return Err(format!(
            "“{raw}” points at a page, not an instance. Enter just the domain, for \
             example mastodon.social."
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(unusable(raw));
    }
    Ok(())
}

/// The canonical `host[:port]`, with the scheme's default port omitted.
fn canonical_host(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    })
}

/// The same hosts the sdk accepts over plain http: the local machine and nothing else.
fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(domain)) => domain == "localhost" || domain.ends_with(".localhost"),
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

fn unusable(raw: &str) -> String {
    format!(
        "“{raw}” is not an instance domain. Enter just the domain, for example \
         mastodon.social."
    )
}

#[cfg(test)]
mod tests;
