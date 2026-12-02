//! Libraries: the shelf and the reader's transport.
//!
//! The API is documented in `nodus-backend/docs/19-library.md` §3. Nothing here interprets
//! `format`: the value is passed through byte-for-byte so the registry in `nodus-pages`
//! is the only place that decides what a layout means.
//!
//! Progress is one row per `(account, library)`. A signed-out reader has no endpoint, so
//! the reader keeps the same shape in `localStorage`; this module only speaks to the
//! server when a session exists.

use serde::Deserialize;

/// The largest page the API will return (`PAGE_MAX` in the contract).
pub const PAGE_MAX: usize = 40;

/// One library, as `GET /api/v1/libraries` and the page envelope carry it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Library {
    pub id: String,
    #[serde(default)]
    pub account_id: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub visibility: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub cover: Option<Cover>,
    #[serde(default)]
    pub item_count: i64,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

/// The cover attachment, with the dimensions the card reserves before the image loads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Cover {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub description: Option<String>,
}

/// The first page of a library, as `GET /api/v1/libraries/{id}` answers it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LibraryPage {
    pub library: Library,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub next_after_position: Option<i64>,
}

/// One position in a library.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub position: i64,
    #[serde(default)]
    pub status: Option<Status>,
    #[serde(default)]
    pub status_uri: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

/// The part of the status DTO a page needs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Status {
    pub id: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub media_attachments: Vec<Attachment>,
}

/// One attachment, including the dimensions the strip reserves.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Attachment {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// The wire has carried dimensions both flat and under `meta.original`; accept both so
    /// the strip can reserve height either way.
    #[serde(default, alias = "width")]
    pub meta_width: Option<u32>,
    #[serde(default, alias = "height")]
    pub meta_height: Option<u32>,
    #[serde(default)]
    pub meta: Option<Meta>,
}

/// Mastodon's nested media metadata.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Meta {
    #[serde(default)]
    pub original: Option<Dimensions>,
    #[serde(default)]
    pub small: Option<Dimensions>,
}

/// One variant's pixel size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Dimensions {
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

impl Attachment {
    /// The intrinsic size the strip reserves, preferring the flat fields.
    #[must_use]
    pub fn dimensions(&self) -> (u32, u32) {
        if let (Some(width), Some(height)) = (self.meta_width, self.meta_height) {
            return (width, height);
        }
        self.meta
            .as_ref()
            .and_then(|meta| meta.original)
            .map_or((0, 0), |size| (size.width, size.height))
    }

    /// The uploader's alt text, or an empty string when they wrote none.
    #[must_use]
    pub fn description(&self) -> String {
        self.description.clone().unwrap_or_default()
    }
}

/// The progress envelope, `{"progress": …|null}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProgressEnvelope {
    #[serde(default)]
    pub progress: Option<ProgressRow>,
}

/// Where the reader last was.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProgressRow {
    pub status_id: String,
    #[serde(default)]
    pub page_index: i64,
    #[serde(default)]
    pub updated_at: Option<String>,
}

/// The transport, or the sentence a signed-out reader gets.
fn transport() -> Result<nodus_mastodon::BrowserInstance, String> {
    super::instance_transport().ok_or_else(|| "Sign in to read your libraries.".to_owned())
}

fn url(path: &[&str]) -> Result<url::Url, String> {
    let mut segments = vec!["api", "v1", "libraries"];
    segments.extend_from_slice(path);
    transport()?
        .url_segments(&segments)
        .map_err(|error| error.to_string())
}

/// Every library this account owns, in the instance's order.
pub async fn shelf() -> Result<Vec<Library>, String> {
    let transport = transport()?;
    transport
        .fetch::<Vec<Library>>(transport.get(url(&[])?))
        .await
        .map_err(|error| error.to_string())
}

/// One library with its first page of items.
pub async fn open(id: &str) -> Result<LibraryPage, String> {
    let transport = transport()?;
    let mut url = url(&[id])?;
    url.set_query(Some(&format!("limit={PAGE_MAX}")));
    transport
        .fetch::<LibraryPage>(transport.get(url))
        .await
        .map_err(|error| error.to_string())
}

/// The next page of items after `after_position`.
pub async fn items(id: &str, after_position: i64) -> Result<Vec<Item>, String> {
    let transport = transport()?;
    let mut url = url(&[id, "items"])?;
    url.set_query(Some(&format!(
        "after_position={after_position}&limit={PAGE_MAX}"
    )));
    transport
        .fetch::<Vec<Item>>(transport.get(url))
        .await
        .map_err(|error| error.to_string())
}

/// The saved position, if one was written.
pub async fn progress(id: &str) -> Result<Option<ProgressRow>, String> {
    let transport = transport()?;
    let envelope: ProgressEnvelope = transport
        .fetch(transport.get(url(&[id, "progress"])?))
        .await
        .map_err(|error| error.to_string())?;
    Ok(envelope.progress)
}

/// Records where the reader is. The endpoint is idempotent, so a repeated write is safe.
pub async fn save_progress(id: &str, status_id: &str, page_index: usize) -> Result<(), String> {
    let transport = transport()?;
    let body = serde_json::to_vec(&serde_json::json!({
        "status_id": status_id,
        "page_index": page_index,
    }))
    .map_err(|error| error.to_string())?;
    transport
        .send_empty(transport.put_body(url(&[id, "progress"])?, body))
        .await
        .map_err(|error| error.to_string())
}
