//! The cursor and backfill headers a paged read answers with.
//!
//! Both paints read the same headers: `Link: <...?max_id=…>; rel="next"` continues a page
//! and `X-Nodus-Backfill: pending|complete` says whether the origin still has remote history
//! queued. Keeping the parsing here keeps the server relay and the browser on one spelling.

/// What one page read said about its continuation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageMeta {
    /// The `max_id` from a `Link: <...>; rel="next"` header, when older rows remain.
    pub next: Option<String>,
    /// Whether the origin still has background backfill queued.
    pub backfill_pending: bool,
}

impl PageMeta {
    /// Reads the two headers that describe a page.
    #[must_use]
    pub fn from_headers(link: Option<&str>, backfill: Option<&str>) -> Self {
        Self {
            next: cursor_from_link(link),
            backfill_pending: backfill_pending_header(backfill),
        }
    }
}

/// The continuation cursor from a `Link` header: `max_id` when present, otherwise
/// `"offset:<n>"` when the header paginates by offset.
#[must_use]
pub fn cursor_from_link(link: Option<&str>) -> Option<String> {
    if let Some(max_id) = max_id_from_link(link) {
        return Some(max_id);
    }
    offset_from_link(link).map(|offset| format!("offset:{offset}"))
}

/// The `offset` query value in a `Link` header, digits only.
#[must_use]
pub fn offset_from_link(link: Option<&str>) -> Option<u32> {
    let link = link?;
    let start = link.find("offset=")? + "offset=".len();
    let rest = &link[start..];
    let end = rest
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse::<u32>().ok()
}

/// The `max_id` query value in a `Link` header.
///
/// A `Link` can carry several targets; the relay and the origin only write the next one, and
/// the value may be a numeric Mastodon id or a Nodus ULID, so every id character is kept.
#[must_use]
pub fn max_id_from_link(link: Option<&str>) -> Option<String> {
    let link = link?;
    let start = link.find("max_id=")? + "max_id=".len();
    let rest = &link[start..];
    let end = rest
        .find(|character: char| {
            !(character.is_ascii_alphanumeric() || character == '-' || character == '_')
        })
        .unwrap_or(rest.len());
    (!rest[..end].is_empty()).then(|| rest[..end].to_owned())
}

/// Whether an `X-Nodus-Backfill` header names pending work.
///
/// `complete`, a missing header and an unknown value all mean there is nothing to poll for:
/// an older instance does not send the header, and polling it would never end.
#[must_use]
pub fn backfill_pending_header(value: Option<&str>) -> bool {
    value.is_some_and(|value| value.trim().eq_ignore_ascii_case("pending"))
}

#[cfg(test)]
mod tests;
