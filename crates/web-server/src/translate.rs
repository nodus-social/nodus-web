//! Translation is a server concern: the provider key stays here, and the browser posts
//! one fragment it is already allowed to read.
//!
//! The request carries the body as the instance sent it. The reply is sanitised with the
//! same allow-list as the timeline, so a provider — or a compromised instance — cannot
//! introduce markup this origin does not already accept.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::json;

use nodus_ui::html;

use crate::App;

/// The longest post body this host hands to the translation provider.
const MAX_TEXT_CHARS: usize = 10_000;
/// The longest content warning this host hands to the translation provider.
const MAX_SPOILER_CHARS: usize = 500;

#[derive(Debug, Deserialize)]
pub struct TranslateRequest {
    /// The post body, already HTML for a Mastodon status and plain text for MFM.
    pub text: String,
    /// The content warning, when the post has one.
    #[serde(default)]
    pub spoiler: Option<String>,
    /// The language the post declares, when it declares one.
    #[serde(default)]
    pub source: Option<String>,
    /// The reader's language.
    #[serde(default)]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranslateResponse {
    pub content: String,
    pub spoiler: Option<String>,
    pub detected_language: Option<String>,
    pub provider: &'static str,
}

#[derive(Debug, Deserialize)]
struct ProviderResponse {
    #[serde(rename = "translatedText")]
    translated_text: String,
    #[serde(rename = "detectedLanguage")]
    detected_language: Option<DetectedLanguage>,
}

#[derive(Debug, Deserialize)]
struct DetectedLanguage {
    language: String,
}

/// Translate one status fragment and its warning.
pub async fn translate(
    State(_app): State<std::sync::Arc<App>>,
    Json(request): Json<TranslateRequest>,
) -> Response {
    let text = request.text.trim();
    if text.is_empty() {
        return error(StatusCode::BAD_REQUEST, "There is nothing to translate.");
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "That post is too long to translate.",
        );
    }
    let spoiler = request
        .spoiler
        .as_deref()
        .map(str::trim)
        .filter(|spoiler| !spoiler.is_empty());
    if let Some(spoiler) = spoiler
        && spoiler.chars().count() > MAX_SPOILER_CHARS
    {
        return error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "That content warning is too long to translate.",
        );
    }
    let target = request
        .target
        .as_deref()
        .filter(|code| language_code(code))
        .unwrap_or("en");
    let source = request
        .source
        .as_deref()
        .filter(|code| language_code(code))
        .unwrap_or("auto");

    let cache_key = format!(
        "{source}\0{target}\0{text}\0{}",
        spoiler.unwrap_or_default()
    );
    if let Some(cached) = cache_get(&cache_key) {
        return Json(cached).into_response();
    }

    // Limit concurrent upstream LibreTranslate calls so auto-translating a full feed
    // queues cleanly instead of overwhelming the 2-core translation container.
    let _permit = translate_semaphore().acquire().await.ok();
    if let Some(cached) = cache_get(&cache_key) {
        return Json(cached).into_response();
    }

    let Ok(endpoint) = std::env::var("NODUS_TRANSLATE_URL") else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Translation is not configured on this server.",
        );
    };
    let endpoint = endpoint.trim();
    if endpoint.is_empty() {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Translation is not configured on this server.",
        );
    }

    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
    {
        Ok(client) => client,
        Err(build_error) => {
            tracing::error!(error = %build_error, "could not build translation client");
            return error(
                StatusCode::BAD_GATEWAY,
                "The translation service is unavailable.",
            );
        }
    };

    let (protected_text, emojis) = protect_shortcodes(text);
    let effective_source = if source == "auto" {
        detect_language(&client, endpoint, &protected_text)
            .await
            .unwrap_or_else(|| "auto".to_owned())
    } else {
        source.to_owned()
    };

    let (content, detected_language) =
        match call(&client, endpoint, &protected_text, &effective_source, target, "html").await {
            Ok((translated, detected)) => {
                let restored = restore_shortcodes(&translated, &emojis);
                let html = if restored.contains('<') {
                    restored
                } else {
                    plain_html(&restored)
                };
                (
                    html::body(&html),
                    detected.or_else(|| (effective_source != "auto").then_some(effective_source.clone())),
                )
            }
            Err(message) => return error(StatusCode::BAD_GATEWAY, &message),
        };
    let spoiler = match spoiler {
        Some(spoiler) => {
            let (protected_spoiler, spoiler_emojis) = protect_shortcodes(spoiler);
            match call(
                &client,
                endpoint,
                &protected_spoiler,
                &effective_source,
                target,
                "text",
            )
            .await
            {
                Ok((translated, _)) => Some(restore_shortcodes(&translated, &spoiler_emojis)),
                Err(_) => Some(spoiler.to_owned()),
            }
        }
        None => None,
    };

    let response_body = TranslateResponse {
        content,
        spoiler,
        detected_language,
        provider: "libretranslate",
    };
    cache_put(cache_key, response_body.clone());
    Json(response_body).into_response()
}

async fn call(
    client: &reqwest::Client,
    endpoint: &str,
    text: &str,
    source: &str,
    target: &str,
    format: &str,
) -> Result<(String, Option<String>), String> {
    let mut body = json!({
        "q": text,
        "source": source,
        "target": target,
        "format": format,
    });
    if let Ok(key) = std::env::var("NODUS_TRANSLATE_API_KEY")
        && !key.trim().is_empty()
    {
        body["api_key"] = json!(key);
    }
    let response = client.post(endpoint).json(&body).send().await.map_err(|error| {
        tracing::warn!(%error, "translation upstream request failed");
        "The translation service is temporarily unavailable.".to_owned()
    })?;
    if !response.status().is_success() {
        return Err(format!(
            "The translation service rejected the request ({}).",
            response.status()
        ));
    }
    let answer: ProviderResponse = response
        .json()
        .await
        .map_err(|error| format!("The translation service sent an unreadable answer: {error}"))?;
    if answer.translated_text.trim().is_empty() {
        return Err("The translation service returned an empty translation.".to_owned());
    }
    Ok((
        answer.translated_text.trim().to_owned(),
        answer
            .detected_language
            .map(|detected| detected.language)
            .filter(|language| !language.trim().is_empty()),
    ))
}

fn plain_html(text: &str) -> String {
    let escaped = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!("<p>{}</p>", escaped.replace('\n', "<br>"))
}

fn language_code(code: &str) -> bool {
    let mut parts = code.split('-');
    let Some(primary) = parts.next() else {
        return false;
    };
    (2..=3).contains(&primary.len())
        && primary
            .chars()
            .all(|character| character.is_ascii_alphabetic())
        && parts.all(|part| {
            (2..=8).contains(&part.len())
                && part
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric())
        })
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(3600);
const CACHE_MAX_ENTRIES: usize = 2000;

fn translate_semaphore() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(2))
}

fn translate_cache() -> &'static std::sync::Mutex<
    std::collections::HashMap<String, (std::time::Instant, TranslateResponse)>,
> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<
            std::collections::HashMap<String, (std::time::Instant, TranslateResponse)>,
        >,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn cache_get(key: &str) -> Option<TranslateResponse> {
    let Ok(mut guard) = translate_cache().lock() else {
        return None;
    };
    if let Some((inserted_at, value)) = guard.get(key) {
        if inserted_at.elapsed() < CACHE_TTL {
            return Some(value.clone());
        }
        guard.remove(key);
    }
    None
}

fn cache_put(key: String, value: TranslateResponse) {
    let Ok(mut guard) = translate_cache().lock() else {
        return;
    };
    let now = std::time::Instant::now();
    if guard.len() >= CACHE_MAX_ENTRIES {
        guard.retain(|_, (inserted_at, _)| now.duration_since(*inserted_at) < CACHE_TTL);
        if guard.len() >= CACHE_MAX_ENTRIES {
            if let Some(oldest_key) = guard
                .iter()
                .min_by_key(|(_, (t, _))| *t)
                .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest_key);
            }
        }
    }
    guard.insert(key, (now, value));
}

/// Replaces `<a ...>...</a>` (links, mentions, hashtags), bare `@mentions`, `#hashtags`,
/// and `:shortcode:` custom emoji tokens with `<span translate="no">NDE{i}Z</span>`
/// placeholders so LibreTranslate never translates, splits, or corrupts semantic markup.
fn protect_shortcodes(input: &str) -> (String, Vec<String>) {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut tokens = Vec::new();
    let mut i = 0;
    let mut in_tag = false;
    while i < bytes.len() {
        let b = bytes[i];
        if !in_tag && b == b'<' {
            let rest = &input[i..];
            let is_anchor = rest.len() >= 2
                && rest.as_bytes()[1].eq_ignore_ascii_case(&b'a')
                && rest
                    .as_bytes()
                    .get(2)
                    .is_some_and(|c| c.is_ascii_whitespace() || *c == b'>');
            if is_anchor {
                if let Some(close_rel) = find_ascii_case_insensitive(rest, "</a>") {
                    let end = i + close_rel + 4;
                    let idx = tokens.len();
                    tokens.push(input[i..end].to_owned());
                    out.push_str(&format!("<span translate=\"no\">NDE{idx}Z</span>"));
                    i = end;
                    continue;
                }
            }
            in_tag = true;
            out.push('<');
            i += 1;
            continue;
        }
        if b == b'>' {
            in_tag = false;
            out.push('>');
            i += 1;
            continue;
        }
        if !in_tag && (input[i..].starts_with("https://") || input[i..].starts_with("http://")) {
            let mut end = i;
            while end < bytes.len()
                && !bytes[end].is_ascii_whitespace()
                && !matches!(bytes[end], b'<' | b'>' | b'"' | b'\'')
            {
                end += 1;
            }
            while end > i && matches!(bytes[end - 1], b'.' | b',' | b';' | b':' | b'!' | b'?' | b')') {
                end -= 1;
            }
            if end > i + 8 {
                let idx = tokens.len();
                tokens.push(input[i..end].to_owned());
                out.push_str(&format!("<span translate=\"no\">NDE{idx}Z</span>"));
                i = end;
                continue;
            }
        }
        if !in_tag && b == b':' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric()
                    || matches!(bytes[end], b'_' | b'-' | b'+'))
            {
                end += 1;
            }
            if end > start && end < bytes.len() && bytes[end] == b':' {
                let token = &input[i..=end];
                let idx = tokens.len();
                tokens.push(token.to_owned());
                out.push_str(&format!("<span translate=\"no\">NDE{idx}Z</span>"));
                i = end + 1;
                continue;
            }
        }
        if !in_tag
            && matches!(b, b'@' | b'#')
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
        {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric()
                    || matches!(bytes[end], b'_' | b'-' | b'.' | b'@'))
            {
                end += 1;
            }
            if end > start {
                let token = &input[i..end];
                let idx = tokens.len();
                tokens.push(token.to_owned());
                out.push_str(&format!("<span translate=\"no\">NDE{idx}Z</span>"));
                i = end;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, tokens)
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return None;
    }
    h.windows(n.len())
        .position(|w| w.eq_ignore_ascii_case(n))
}

fn restore_shortcodes(input: &str, emojis: &[String]) -> String {
    let mut out = input.to_owned();
    for (idx, token) in emojis.iter().enumerate() {
        let wrapped = format!("<span translate=\"no\">NDE{idx}Z</span>");
        out = out.replace(&wrapped, token);
        let bare = format!("NDE{idx}Z");
        out = out.replace(&bare, token);
    }
    out
}

/// Strips HTML tags and emoji placeholders so `/detect` sees only natural language text
/// rather than English HTML tags/URLs.
fn strip_html_for_detect(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace()
        .filter(|w| !w.starts_with("http://") && !w.starts_with("https://") && !w.starts_with("NDE"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Deserialize)]
struct DetectEntry {
    language: String,
    #[serde(default)]
    confidence: f64,
}

async fn detect_language(client: &reqwest::Client, translate_url: &str, html: &str) -> Option<String> {
    let plain = strip_html_for_detect(html);
    if plain.trim().is_empty() {
        return None;
    }
    let detect_url = translate_url
        .strip_suffix("/translate")
        .map(|base| format!("{base}/detect"))?;
    let mut body = json!({ "q": plain });
    if let Ok(key) = std::env::var("NODUS_TRANSLATE_API_KEY")
        && !key.trim().is_empty()
    {
        body["api_key"] = json!(key);
    }
    let resp = client.post(detect_url).json(&body).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let entries: Vec<DetectEntry> = resp.json().await.ok()?;
    entries
        .into_iter()
        .filter(|e| language_code(&e.language) && e.confidence > 0.0)
        .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
        .map(|e| e.language)
}

#[cfg(test)]
#[path = "translate_tests.rs"]
mod tests;
