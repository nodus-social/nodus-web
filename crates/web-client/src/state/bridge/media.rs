//! The media library: every picture this account uploaded, and the one delete.
//!
//! `GET /api/v1/media/library` answers rows naming what still uses each picture. The
//! server decides whether a delete is allowed, and says why in a 422 when it is not: that
//! sentence is returned as-is rather than rephrased, because "still used by a post" is the
//! server's own answer about the row the reader just clicked.

use serde::Deserialize;

/// One row, as `GET /api/v1/media/library` answers it.
///
/// The server sends more per row than this screen shows (`type`, `size`, dimensions and
/// digest), and `description` is optional because the backend is still adding it; only `id`
/// is required, while unknown fields and absent optional fields are tolerated so one added
/// field cannot blank the library.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Row {
    pub id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub preview_url: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub created_at: Option<String>,
    /// `status`, `style`, `library` or `none`.
    #[serde(default)]
    pub usage: String,
    #[serde(default)]
    pub usage_id: Option<String>,
    #[serde(default)]
    pub duplicate_of: Option<String>,
}

/// The envelope `GET /api/v1/media/library` answers with.
///
/// The rows travel under `media` beside the page `limit`; this screen shows the whole
/// answer it was given and never pages, so the bound is ignored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct LibraryPayload {
    #[serde(default)]
    media: Vec<Row>,
}

impl Row {
    /// The picture to draw: the preview when the server sent one.
    #[must_use]
    pub fn picture(&self) -> &str {
        if self.preview_url.is_empty() {
            &self.url
        } else {
            &self.preview_url
        }
    }
}

/// The media library transport, or the sentence a signed-out reader gets.
fn transport() -> Result<nodus_mastodon::BrowserInstance, String> {
    super::instance_transport()
        .ok_or_else(|| "Sign in to see the pictures you uploaded.".to_owned())
}

fn library_url(id: Option<&str>) -> Result<url::Url, String> {
    let mut segments = vec!["api", "v1", "media", "library"];
    if let Some(id) = id {
        segments.push(id);
    }
    transport()?
        .url_segments(&segments)
        .map_err(|error| error.to_string())
}

/// Reads the whole library.
pub async fn load() -> Result<Vec<Row>, String> {
    let transport = transport()?;
    let payload: LibraryPayload = transport
        .fetch(transport.get(library_url(None)?))
        .await
        .map_err(|error| error.to_string())?;
    Ok(payload.media)
}

/// Deletes one picture.
///
/// A 422 is the server naming what still holds it, so the message is handed back exactly as
/// the server wrote it: it is the explanation the row shows, not a decode failure.
pub async fn delete(id: &str) -> Result<(), String> {
    let transport = transport()?;
    match transport
        .send_empty(transport.delete(library_url(Some(id))?))
        .await
    {
        Ok(()) => Ok(()),
        Err(nodus_mastodon::Error::Status {
            status: 422,
            message,
        }) if !message.trim().is_empty() => Err(message),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_envelope_yields_its_rows() {
        let answer = r#"{
            "media": [{
                "id": "7",
                "url": "https://files.example/7.png",
                "preview_url": "https://files.example/7_small.png",
                "description": "A red bicycle",
                "created_at": "2026-11-07T12:00:00Z",
                "usage": "none",
                "usage_id": null,
                "duplicate_of": null,
                "type": "image",
                "size": 1234,
                "width": 640,
                "height": 480,
                "digest": "abc"
            }],
            "limit": 40
        }"#;
        let payload: LibraryPayload = serde_json::from_str(answer).expect("the envelope parses");
        assert_eq!(payload.media.len(), 1);
        assert_eq!(payload.media[0].id, "7");
        assert_eq!(payload.media[0].kind, "image");
        assert_eq!(payload.media[0].usage, "none");
        assert_eq!(
            payload.media[0].picture(),
            "https://files.example/7_small.png"
        );
    }

    #[test]
    fn a_row_missing_its_optional_fields_still_parses() {
        let row: Row = serde_json::from_str(r#"{"id":"8"}"#).expect("a sparse row parses");
        assert_eq!(row.id, "8");
        assert!(row.kind.is_empty());
        assert!(row.url.is_empty());
        assert_eq!(row.picture(), "");
        assert_eq!(row.usage, "");
        assert_eq!(row.created_at, None);
    }

    #[test]
    fn a_row_without_an_id_is_refused() {
        let row: Result<Row, _> = serde_json::from_str(r#"{"url":"https://files.example/9.png"}"#);
        assert!(row.is_err(), "a row without an id has no key or delete URL");
    }

    #[test]
    fn an_empty_envelope_is_an_empty_library() {
        let empty: LibraryPayload =
            serde_json::from_str(r#"{"media":[],"limit":40}"#).expect("an empty list parses");
        assert!(empty.media.is_empty());
        let omitted: LibraryPayload =
            serde_json::from_str("{}").expect("a missing list is empty, not malformed");
        assert!(omitted.media.is_empty());
    }
}
