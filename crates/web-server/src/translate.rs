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
/// Number of beam-search alternatives requested from LibreTranslate to recover from
/// short-hypothesis truncation (notably on CJK segments containing ASCII tokens).
const TRANSLATE_ALTERNATIVES: usize = 3;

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
    /// Whether `content` is a real translation. Skipped or no-op replies keep the original
    /// text and set this to false so the browser does not present it as translated.
    pub translated: bool,
}

#[derive(Debug, Deserialize)]
struct BatchProviderResponse {
    #[serde(rename = "translatedText")]
    translated_text: Vec<String>,
    #[serde(default)]
    alternatives: Vec<Vec<String>>,
    #[serde(rename = "detectedLanguage", default)]
    detected_language: Option<DetectedLanguageField>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum DetectedLanguageField {
    Many(Vec<DetectedLanguage>),
    One(DetectedLanguage),
}

#[derive(Debug, Deserialize)]
struct DetectedLanguage {
    language: String,
    #[serde(default)]
    confidence: f64,
}

#[derive(Debug, PartialEq, Eq)]
enum Piece {
    Literal { text: String, is_markup: bool },
    Text(String),
}

enum SubSeg {
    Segment(usize),
    Static(String),
}

enum CompiledPiece {
    Literal {
        text: String,
    },
    Text {
        leading_ws: String,
        subs: Vec<SubSeg>,
        trailing_ws: String,
    },
}

struct CompiledFragment {
    pieces: Vec<CompiledPiece>,
    segments: Vec<String>,
}

/// Whether this server has a translation provider configured for server-side previews.
#[must_use]
pub(crate) fn configured() -> bool {
    std::env::var("NODUS_TRANSLATE_URL")
        .ok()
        .is_some_and(|endpoint| !endpoint.trim().is_empty())
}

/// Translate one status fragment for a public link preview, without the HTTP layer.
///
/// Uses a dedicated single-permit semaphore with `try_acquire()` and a short timeout so
/// unauthenticated preview traffic cannot saturate interactive translations or stall SSR.
/// Errors are the same messages the public endpoint reports; a preview treats any error as
/// "no translation available" and falls back to the original post.
pub(crate) async fn translate_preview(
    text: &str,
    spoiler: Option<&str>,
    source: Option<&str>,
    target: &str,
) -> Result<TranslateResponse, String> {
    translate_request_with_mode(text, spoiler, source, Some(target), true)
        .await
        .map_err(|(_, message)| message)
}

/// Translate one status fragment and its warning.
pub async fn translate(
    State(_app): State<std::sync::Arc<App>>,
    Json(request): Json<TranslateRequest>,
) -> Response {
    match translate_request_with_mode(
        &request.text,
        request.spoiler.as_deref(),
        request.source.as_deref(),
        request.target.as_deref(),
        false,
    )
    .await
    {
        Ok(body) => Json(body).into_response(),
        Err((status, message)) => error(status, &message),
    }
}

async fn translate_request_with_mode(
    raw_text: &str,
    raw_spoiler: Option<&str>,
    raw_source: Option<&str>,
    raw_target: Option<&str>,
    preview: bool,
) -> Result<TranslateResponse, (StatusCode, String)> {
    let text = raw_text.trim();
    if text.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "There is nothing to translate.".to_owned(),
        ));
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "That post is too long to translate.".to_owned(),
        ));
    }
    let spoiler = raw_spoiler
        .map(str::trim)
        .filter(|spoiler| !spoiler.is_empty());
    if let Some(spoiler) = spoiler
        && spoiler.chars().count() > MAX_SPOILER_CHARS
    {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "That content warning is too long to translate.".to_owned(),
        ));
    }
    let target = raw_target
        .filter(|code| language_code(code))
        .unwrap_or("en");
    let source = raw_source
        .filter(|code| language_code(code))
        .unwrap_or("auto");

    // A declared language that matches the target needs no provider call, unless script
    // evidence contradicts the declaration (e.g. kana declared as Korean).
    if let Some(precheck_source) = precheck_source(text, source)
        && same_language_code(&precheck_source, target)
    {
        return Ok(skipped_response(text, spoiler, Some(precheck_source)));
    }

    let format = if text.contains('<') { "html" } else { "text" };
    let cache_key = translate_cache_key(source, target, format, text, spoiler);
    if let Some(cached) = cache_get(&cache_key) {
        return Ok(cached);
    }

    // Preview traffic uses its own non-queueing permit so spoofed crawler requests cannot
    // saturate the interactive semaphore or stall SSR behind slow upstream calls.
    let _permit = if preview {
        let permit = preview_translate_semaphore().try_acquire().map_err(|_| {
            (
                StatusCode::TOO_MANY_REQUESTS,
                "Translation preview is busy.".to_owned(),
            )
        })?;
        Some(permit)
    } else {
        translate_semaphore().acquire().await.ok()
    };
    if let Some(cached) = cache_get(&cache_key) {
        return Ok(cached);
    }

    let Ok(endpoint) = std::env::var("NODUS_TRANSLATE_URL") else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "Translation is not configured on this server.".to_owned(),
        ));
    };
    let endpoint = endpoint.trim();
    if endpoint.is_empty() {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "Translation is not configured on this server.".to_owned(),
        ));
    }

    let timeout = if preview {
        PREVIEW_TIMEOUT
    } else {
        INTERACTIVE_TIMEOUT
    };
    let client = match reqwest::Client::builder().timeout(timeout).build() {
        Ok(client) => client,
        Err(build_error) => {
            tracing::error!(error = %build_error, "could not build translation client");
            return Err((
                StatusCode::BAD_GATEWAY,
                "The translation service is unavailable.".to_owned(),
            ));
        }
    };

    let response_body = if preview {
        match tokio::time::timeout(
            PREVIEW_TIMEOUT,
            run_upstream(&client, endpoint, text, spoiler, source, target),
        )
        .await
        {
            Ok(result) => result?,
            Err(_) => {
                return Err((
                    StatusCode::GATEWAY_TIMEOUT,
                    "The translation preview timed out.".to_owned(),
                ));
            }
        }
    } else {
        run_upstream(&client, endpoint, text, spoiler, source, target).await?
    };
    cache_response(cache_key, &response_body);
    Ok(response_body)
}

async fn run_upstream(
    client: &reqwest::Client,
    endpoint: &str,
    text: &str,
    spoiler: Option<&str>,
    source: &str,
    target: &str,
) -> Result<TranslateResponse, (StatusCode, String)> {
    let parse_html = text.contains('<');
    let body_compiled = compile_fragment(text, parse_html);
    let spoiler_compiled = spoiler.map(|spoiler| compile_fragment(spoiler, false));
    let plain = plain_for_source_resolution(&body_compiled, spoiler_compiled.as_ref());
    let effective_source = resolve_source(client, endpoint, source, &plain).await;
    if effective_source != "auto" && same_language_code(&effective_source, target) {
        return Ok(skipped_response(text, spoiler, Some(effective_source)));
    }

    let (content, detected_language) = match translate_compiled(
        client,
        endpoint,
        body_compiled,
        &effective_source,
        target,
        parse_html,
    )
    .await
    {
        Ok((translated, detected)) => {
            let html = if parse_html {
                translated
            } else {
                plain_html(&translated)
            };
            (html::body(&html), detected)
        }
        Err(message) => return Err((StatusCode::BAD_GATEWAY, message)),
    };

    let spoiler_out = match spoiler {
        Some(spoiler) => {
            match translate_fragment(client, endpoint, spoiler, &effective_source, target, false)
                .await
            {
                Ok((translated, _)) => Some(translated),
                Err(_) => Some(spoiler.to_owned()),
            }
        }
        None => None,
    };

    let detected_output = if effective_source == "auto" {
        detected_language
    } else {
        Some(effective_source)
    };
    let content_changed = !is_noop_content(text, parse_html, &content);
    let spoiler_changed = match (spoiler, spoiler_out.as_deref()) {
        (Some(original), Some(translated)) => !normalized_equivalent(original, translated),
        _ => false,
    };
    if !content_changed && !spoiler_changed {
        return Ok(skipped_response(text, spoiler, detected_output));
    }

    Ok(TranslateResponse {
        content,
        spoiler: spoiler_out,
        detected_language: detected_output,
        provider: "libretranslate",
        translated: true,
    })
}

fn skipped_response(
    text: &str,
    spoiler: Option<&str>,
    language: Option<String>,
) -> TranslateResponse {
    let parse_html = text.contains('<');
    let original = if parse_html {
        html::body(text)
    } else {
        html::body(&plain_html(text))
    };
    TranslateResponse {
        content: original,
        spoiler: spoiler.map(str::to_owned),
        detected_language: language,
        provider: "libretranslate",
        translated: false,
    }
}

fn plain_for_source_resolution(
    body: &CompiledFragment,
    spoiler: Option<&CompiledFragment>,
) -> String {
    let mut plain = body.segments.join(" ");
    if let Some(spoiler) = spoiler {
        for segment in &spoiler.segments {
            if !plain.is_empty() {
                plain.push(' ');
            }
            plain.push_str(segment);
        }
    }
    plain
}

fn precheck_source(text: &str, declared: &str) -> Option<String> {
    if let Some(script) = script_language_hint(text) {
        return Some(script.to_owned());
    }
    if declared == "auto" {
        return None;
    }
    let primary = primary_language(declared);
    if script_counts(text).han > 0 && !is_cjk_language(&primary) {
        // A Han-script post declared as a non-CJK language is a contradiction; let
        // `resolve_source` detect it instead of trusting the declaration.
        return None;
    }
    Some(declared.to_owned())
}

async fn resolve_source(
    client: &reqwest::Client,
    endpoint: &str,
    declared: &str,
    plain: &str,
) -> String {
    if let Some(script) = script_language_hint(plain) {
        return script.to_owned();
    }
    let counts = script_counts(plain);
    let has_letters = counts.kana + counts.hangul + counts.han + counts.latin > 0;
    if declared != "auto" {
        let primary = primary_language(declared);
        if counts.han > 0 && !is_cjk_language(&primary) {
            if let Some(detected) = detect_language(client, endpoint, plain).await
                && detected_matches_script(plain, &detected)
            {
                return detected;
            }
            return "auto".to_owned();
        }
        return declared.to_owned();
    }
    if !has_letters {
        return "auto".to_owned();
    }
    if let Some(detected) = detect_language(client, endpoint, plain).await
        && detected_matches_script(plain, &detected)
    {
        return detected;
    }
    "auto".to_owned()
}

fn is_noop_content(original_text: &str, parse_html: bool, translated_html: &str) -> bool {
    let original_html = if parse_html {
        html::body(original_text)
    } else {
        html::body(&plain_html(original_text))
    };
    normalized_equivalent(&original_html, translated_html)
}

async fn translate_fragment(
    client: &reqwest::Client,
    endpoint: &str,
    input: &str,
    source: &str,
    target: &str,
    parse_html: bool,
) -> Result<(String, Option<String>), String> {
    let compiled = compile_fragment(input, parse_html);
    translate_compiled(client, endpoint, compiled, source, target, parse_html).await
}

struct BatchResults {
    primaries: Vec<String>,
    alternatives: Vec<Vec<String>>,
    detected: Option<String>,
}

async fn fetch_batch_results(
    client: &reqwest::Client,
    endpoint: &str,
    segments: &[String],
    source: &str,
    target: &str,
) -> Result<BatchResults, String> {
    // A mixed-script post cannot be translated with one forced source: group segments by
    // the language their own script (or overall declaration) indicates.
    let mut grouped: Vec<(String, Vec<usize>)> = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let segment_source = segment_source_for(segment, source);
        if let Some((_, indices)) = grouped
            .iter_mut()
            .find(|(group, _)| *group == segment_source)
        {
            indices.push(index);
        } else {
            grouped.push((segment_source, vec![index]));
        }
    }

    let mut primaries = vec![String::new(); segments.len()];
    let mut alternatives: Vec<Vec<String>> = vec![Vec::new(); segments.len()];
    let mut detected_votes: Vec<(String, usize)> = Vec::new();
    for (group_source, indices) in grouped {
        let queries: Vec<String> = indices
            .iter()
            .map(|&index| segments[index].clone())
            .collect();
        let (group_primaries, group_alternatives, group_detected) =
            call_batch(client, endpoint, &queries, &group_source, target).await?;
        for (position, &segment_index) in indices.iter().enumerate() {
            primaries[segment_index] = group_primaries[position].clone();
            alternatives[segment_index] = group_alternatives
                .get(position)
                .cloned()
                .unwrap_or_default();
        }
        if let Some(detected) = group_detected {
            detected_votes.push((detected, indices.len()));
        }
    }
    Ok(BatchResults {
        primaries,
        alternatives,
        detected: combine_detected(detected_votes, segments),
    })
}

async fn retry_untranslated_segments(
    client: &reqwest::Client,
    endpoint: &str,
    segments: &[String],
    source: &str,
    target: &str,
    chosen: &mut [Option<String>],
) {
    let mut retry_groups: Vec<(String, Vec<(usize, String)>)> = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let needs_retry = chosen[index].as_ref().is_none_or(|candidate| {
            is_hallucinated_translation(segment, candidate)
                || normalized_equivalent(segment, candidate)
                || !candidate_matches_target(candidate, target)
        });
        if !needs_retry {
            continue;
        }
        let cleaned = strip_decorative_symbols(segment);
        let base_source = segment_source_for(segment, source);
        let retry_source =
            script_language_hint(segment).map_or_else(|| base_source.clone(), str::to_owned);
        if cleaned.is_empty() || (cleaned == *segment && retry_source == base_source) {
            continue;
        }
        if let Some((_, group)) = retry_groups
            .iter_mut()
            .find(|(group_source, _)| *group_source == retry_source)
        {
            group.push((index, cleaned));
        } else {
            retry_groups.push((retry_source, vec![(index, cleaned)]));
        }
    }
    for (retry_source, entries) in retry_groups {
        let queries: Vec<String> = entries.iter().map(|(_, query)| query.clone()).collect();
        if let Ok((retry_primaries, retry_alternatives, _)) =
            call_batch(client, endpoint, &queries, &retry_source, target).await
        {
            for (position, (segment_index, cleaned)) in entries.into_iter().enumerate() {
                let alts = retry_alternatives
                    .get(position)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                if let Some(candidate) =
                    pick_best_candidate(&cleaned, &retry_primaries[position], alts, target)
                {
                    chosen[segment_index] = Some(candidate);
                }
            }
        }
    }
}

/// Fallback for stubborn CJK segments with a leading ASCII token where even all beam
/// alternatives dropped the CJK tail (e.g. `FOOBAR新刊サンプルです！` -> `FOOBAR`).
async fn retry_truncated_cjk_tails(
    client: &reqwest::Client,
    endpoint: &str,
    segments: &[String],
    source: &str,
    target: &str,
    chosen: &mut [Option<String>],
) {
    let mut retries: Vec<(usize, String, String)> = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let current = chosen[index].as_deref().unwrap_or(segment.as_str());
        if segment.chars().filter(|&c| is_cjk_char(c)).count() >= 4
            && let Some((prefix, tail)) = split_leading_ascii_token(segment)
            && current.trim().chars().count() <= prefix.chars().count() + 2
        {
            retries.push((index, prefix.to_owned(), tail.to_owned()));
        }
    }
    for (index, prefix, tail) in retries {
        let retry_source = segment_source_for(&tail, source);
        let queries = vec![tail.clone()];
        if let Ok((tail_primaries, tail_alternatives, _)) =
            call_batch(client, endpoint, &queries, &retry_source, target).await
        {
            let alts = tail_alternatives.first().map(Vec::as_slice).unwrap_or(&[]);
            if let Some(translated_tail) =
                pick_best_candidate(&tail, &tail_primaries[0], alts, target)
            {
                let translated_tail = translated_tail.trim();
                if !translated_tail.is_empty() {
                    chosen[index] = Some(format!("{prefix} {translated_tail}"));
                }
            }
        }
    }
}

async fn translate_compiled(
    client: &reqwest::Client,
    endpoint: &str,
    compiled: CompiledFragment,
    source: &str,
    target: &str,
    parse_html: bool,
) -> Result<(String, Option<String>), String> {
    if compiled.segments.is_empty() {
        let assembled = reassemble(&compiled.pieces, &[], parse_html);
        return Ok((assembled, (source != "auto").then_some(source.to_owned())));
    }

    let BatchResults {
        primaries,
        alternatives,
        detected,
    } = fetch_batch_results(client, endpoint, &compiled.segments, source, target).await?;
    let mut chosen: Vec<Option<String>> = compiled
        .segments
        .iter()
        .enumerate()
        .map(|(index, segment)| {
            let alts = alternatives.get(index).map(Vec::as_slice).unwrap_or(&[]);
            pick_best_candidate(segment, &primaries[index], alts, target)
        })
        .collect();
    retry_untranslated_segments(
        client,
        endpoint,
        &compiled.segments,
        source,
        target,
        &mut chosen,
    )
    .await;
    retry_truncated_cjk_tails(
        client,
        endpoint,
        &compiled.segments,
        source,
        target,
        &mut chosen,
    )
    .await;
    let chosen: Vec<String> = chosen
        .into_iter()
        .enumerate()
        .map(|(index, candidate)| candidate.unwrap_or_else(|| compiled.segments[index].clone()))
        .collect();

    Ok((reassemble(&compiled.pieces, &chosen, parse_html), detected))
}

async fn call_batch(
    client: &reqwest::Client,
    endpoint: &str,
    segments: &[String],
    source: &str,
    target: &str,
) -> Result<(Vec<String>, Vec<Vec<String>>, Option<String>), String> {
    let mut body = json!({
        "q": segments,
        "source": source,
        "target": target,
        "format": "text",
        "alternatives": TRANSLATE_ALTERNATIVES,
    });
    if let Ok(key) = std::env::var("NODUS_TRANSLATE_API_KEY")
        && !key.trim().is_empty()
    {
        body["api_key"] = json!(key);
    }
    let response = client
        .post(endpoint)
        .json(&body)
        .send()
        .await
        .map_err(|error| {
            tracing::warn!(%error, "translation upstream request failed");
            "The translation service is temporarily unavailable.".to_owned()
        })?;
    if !response.status().is_success() {
        return Err(format!(
            "The translation service rejected the request ({}).",
            response.status()
        ));
    }
    let answer: BatchProviderResponse = response
        .json()
        .await
        .map_err(|error| format!("The translation service sent an unreadable answer: {error}"))?;
    if answer.translated_text.len() != segments.len() {
        return Err(format!(
            "The translation service returned {} segments for {} inputs.",
            answer.translated_text.len(),
            segments.len()
        ));
    }
    Ok((
        answer.translated_text,
        answer.alternatives,
        dominant_detected(answer.detected_language),
    ))
}

fn dominant_detected(field: Option<DetectedLanguageField>) -> Option<String> {
    let items = match field {
        Some(DetectedLanguageField::One(item)) => vec![item],
        Some(DetectedLanguageField::Many(items)) => items,
        None => return None,
    };
    let entries: Vec<DetectedLanguage> = items
        .into_iter()
        .filter(|entry| language_code(&entry.language))
        .collect();
    if entries.is_empty() {
        return None;
    }
    if entries.iter().any(|entry| entry.confidence > 0.0) {
        let scale = confidence_scale(entries.iter().map(|entry| entry.confidence));
        return entries
            .into_iter()
            .filter(|entry| entry.confidence * scale >= MIN_DETECT_CONFIDENCE)
            .max_by(|left, right| left.confidence.total_cmp(&right.confidence))
            .map(|entry| entry.language);
    }
    // Providers that omit confidences still report per-segment languages; take the majority.
    let mut counts: Vec<(String, usize)> = Vec::new();
    for entry in entries {
        if let Some((_, count)) = counts
            .iter_mut()
            .find(|(language, _)| *language == entry.language)
        {
            *count += 1;
        } else {
            counts.push((entry.language, 1));
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(language, _)| language)
}

fn combine_detected(votes: Vec<(String, usize)>, segments: &[String]) -> Option<String> {
    let joined = segments.join(" ");
    if let Some(script) = script_language_hint(&joined) {
        return Some(script.to_owned());
    }
    votes
        .into_iter()
        .filter(|(language, _)| detected_matches_script(&joined, language))
        .max_by_key(|(_, weight)| *weight)
        .map(|(language, _)| language)
}

fn segment_source_for(segment: &str, overall_source: &str) -> String {
    if let Some(script) = script_language_hint(segment) {
        return script.to_owned();
    }
    let overall_primary = primary_language(overall_source);
    let overall_cjk = overall_source != "auto" && is_cjk_language(&overall_primary);
    if script_counts(segment).han > 0 {
        if overall_cjk {
            return overall_source.to_owned();
        }
        return "auto".to_owned();
    }
    if overall_source != "auto" && !overall_cjk {
        return overall_source.to_owned();
    }
    // A Latin segment inside a Japanese post usually belongs to a different language; let
    // the provider detect it instead of forcing the other segment's source onto it.
    "auto".to_owned()
}

fn compile_fragment(input: &str, parse_html: bool) -> CompiledFragment {
    let raw_pieces = tokenize_pieces(input, parse_html);
    let mut pieces = Vec::with_capacity(raw_pieces.len());
    let mut segments = Vec::new();

    for piece in raw_pieces {
        match piece {
            Piece::Literal { text, .. } => {
                pieces.push(CompiledPiece::Literal { text });
            }
            Piece::Text(raw) => {
                let decoded = if parse_html {
                    decode_html_entities(&raw)
                } else {
                    raw
                };
                let leading_end = decoded
                    .char_indices()
                    .find(|(_, ch)| !ch.is_whitespace())
                    .map(|(idx, _)| idx)
                    .unwrap_or(decoded.len());
                if leading_end == decoded.len() {
                    pieces.push(CompiledPiece::Text {
                        leading_ws: decoded,
                        subs: Vec::new(),
                        trailing_ws: String::new(),
                    });
                    continue;
                }
                let trailing_start = decoded
                    .char_indices()
                    .rev()
                    .find(|(_, ch)| !ch.is_whitespace())
                    .map(|(idx, ch)| idx + ch.len_utf8())
                    .unwrap_or(leading_end);
                let leading_ws = decoded[..leading_end].to_owned();
                let core = &decoded[leading_end..trailing_start];
                let trailing_ws = decoded[trailing_start..].to_owned();

                let mut subs = Vec::new();
                for sub in split_cjk_sentences(core) {
                    if sub.is_empty() {
                        continue;
                    }
                    if sub.chars().any(char::is_alphabetic) {
                        let idx = segments.len();
                        segments.push(sub.to_owned());
                        subs.push(SubSeg::Segment(idx));
                    } else {
                        subs.push(SubSeg::Static(sub.to_owned()));
                    }
                }
                pieces.push(CompiledPiece::Text {
                    leading_ws,
                    subs,
                    trailing_ws,
                });
            }
        }
    }

    CompiledFragment { pieces, segments }
}

fn reassemble(pieces: &[CompiledPiece], chosen: &[String], parse_html: bool) -> String {
    let mut out = String::new();
    for piece in pieces {
        match piece {
            CompiledPiece::Literal { text, .. } => {
                out.push_str(text);
            }
            CompiledPiece::Text {
                leading_ws,
                subs,
                trailing_ws,
            } => {
                let mut core = String::new();
                for sub in subs {
                    let part = match sub {
                        SubSeg::Segment(idx) => chosen.get(*idx).map(String::as_str).unwrap_or(""),
                        SubSeg::Static(s) => s.as_str(),
                    };
                    if part.is_empty() {
                        continue;
                    }
                    if !core.is_empty()
                        && !core.ends_with(char::is_whitespace)
                        && !part.starts_with(char::is_whitespace)
                    {
                        core.push(' ');
                    }
                    core.push_str(part);
                }
                let joined = format!("{leading_ws}{core}{trailing_ws}");
                if parse_html {
                    out.push_str(&escape_html_text(&joined));
                } else {
                    out.push_str(&joined);
                }
            }
        }
    }
    out
}

/// Tokenizes HTML or plain text into preserved literals (`<a>...</a>`, HTML tags,
/// newlines in plain text mode, bare URLs, `:shortcode:` emojis, bare `@mentions`/`#hashtags`)
/// and translatable text runs.
fn tokenize_pieces(input: &str, parse_html: bool) -> Vec<Piece> {
    let bytes = input.as_bytes();
    let mut pieces = Vec::new();
    let mut buf = String::new();
    let mut i = 0;

    let flush_buf = |buf: &mut String, pieces: &mut Vec<Piece>| {
        if !buf.is_empty() {
            pieces.push(Piece::Text(std::mem::take(buf)));
        }
    };

    while i < bytes.len() {
        let b = bytes[i];
        if parse_html && b == b'<' {
            let rest = &input[i..];
            let is_anchor = rest.len() >= 2
                && rest.as_bytes()[1].eq_ignore_ascii_case(&b'a')
                && rest
                    .as_bytes()
                    .get(2)
                    .is_some_and(|c| c.is_ascii_whitespace() || *c == b'>');
            if is_anchor && let Some(close_rel) = find_ascii_case_insensitive(rest, "</a>") {
                let end = i + close_rel + 4;
                flush_buf(&mut buf, &mut pieces);
                pieces.push(Piece::Literal {
                    text: input[i..end].to_owned(),
                    is_markup: true,
                });
                i = end;
                continue;
            }
            if let Some(gt_rel) = rest.find('>') {
                let end = i + gt_rel + 1;
                flush_buf(&mut buf, &mut pieces);
                pieces.push(Piece::Literal {
                    text: input[i..end].to_owned(),
                    is_markup: true,
                });
                i = end;
                continue;
            }
            // An unclosed tag is markup, not translatable prose: keep the remainder as a
            // literal so the sanitizer decides its fate instead of sending it upstream.
            flush_buf(&mut buf, &mut pieces);
            pieces.push(Piece::Literal {
                text: input[i..].to_owned(),
                is_markup: true,
            });
            break;
        }
        if !parse_html && b == b'\n' {
            flush_buf(&mut buf, &mut pieces);
            pieces.push(Piece::Literal {
                text: "\n".to_owned(),
                is_markup: false,
            });
            i += 1;
            continue;
        }
        if input[i..].starts_with("https://") || input[i..].starts_with("http://") {
            let mut end = i;
            while end < bytes.len()
                && !bytes[end].is_ascii_whitespace()
                && !matches!(bytes[end], b'<' | b'>' | b'"' | b'\'')
            {
                end += 1;
            }
            while end > i
                && matches!(
                    bytes[end - 1],
                    b'.' | b',' | b';' | b':' | b'!' | b'?' | b')'
                )
            {
                end -= 1;
            }
            if end > i + 8 {
                flush_buf(&mut buf, &mut pieces);
                pieces.push(Piece::Literal {
                    text: input[i..end].to_owned(),
                    is_markup: false,
                });
                i = end;
                continue;
            }
        }
        if b == b':' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'-' | b'+'))
            {
                end += 1;
            }
            if end > start && end < bytes.len() && bytes[end] == b':' {
                flush_buf(&mut buf, &mut pieces);
                pieces.push(Piece::Literal {
                    text: input[i..=end].to_owned(),
                    is_markup: false,
                });
                i = end + 1;
                continue;
            }
        }
        if matches!(b, b'@' | b'#')
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
            && !(b == b'#' && i > 0 && bytes[i - 1] == b'&')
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
                flush_buf(&mut buf, &mut pieces);
                pieces.push(Piece::Literal {
                    text: input[i..end].to_owned(),
                    is_markup: false,
                });
                i = end;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        buf.push(ch);
        i += ch.len_utf8();
    }
    flush_buf(&mut buf, &mut pieces);
    pieces
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return None;
    }
    h.windows(n.len()).position(|w| w.eq_ignore_ascii_case(n))
}

fn decode_html_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        if let Some(after) = rest.strip_prefix("&amp;") {
            out.push('&');
            i = s.len() - after.len();
        } else if let Some(after) = rest.strip_prefix("&lt;") {
            out.push('<');
            i = s.len() - after.len();
        } else if let Some(after) = rest.strip_prefix("&gt;") {
            out.push('>');
            i = s.len() - after.len();
        } else if let Some(after) = rest.strip_prefix("&quot;") {
            out.push('"');
            i = s.len() - after.len();
        } else if let Some(after) = rest.strip_prefix("&#39;") {
            out.push('\'');
            i = s.len() - after.len();
        } else if let Some(after) = rest.strip_prefix("&apos;") {
            out.push('\'');
            i = s.len() - after.len();
        } else if rest.len() >= 6 && rest.as_bytes()[..6].eq_ignore_ascii_case(b"&#x27;") {
            out.push('\'');
            i += 6;
        } else if let Some(after) = rest.strip_prefix("&nbsp;") {
            out.push(' ');
            i = s.len() - after.len();
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn escape_html_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Splits text after runs of full-width CJK sentence terminators (`。`, `！`, `？`) when
/// bracket/quote nesting depth is 0.
fn split_cjk_sentences(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth: usize = 0;
    let mut start = 0;
    let mut i = 0;

    while i < s.len() {
        let ch = s[i..].chars().next().unwrap();
        let next = i + ch.len_utf8();
        match ch {
            '「' | '『' | '（' | '(' | '【' | '《' => {
                depth += 1;
                i = next;
            }
            '」' | '』' | '）' | ')' | '】' | '》' => {
                depth = depth.saturating_sub(1);
                i = next;
            }
            '。' | '！' | '？' if depth == 0 => {
                let mut end = next;
                while end < s.len() {
                    let c2 = s[end..].chars().next().unwrap();
                    if matches!(c2, '。' | '！' | '？') {
                        end += c2.len_utf8();
                    } else {
                        break;
                    }
                }
                let piece = s[start..end].trim();
                if !piece.is_empty() {
                    out.push(piece);
                }
                start = end;
                i = end;
            }
            _ => {
                i = next;
            }
        }
    }

    let tail = s[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn is_kana(ch: char) -> bool {
    matches!(
        ch,
        '\u{3040}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{FF66}'..='\u{FF9D}'
    )
}

fn is_hangul(ch: char) -> bool {
    matches!(
        ch,
        '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}'
    )
}

fn is_han(ch: char) -> bool {
    matches!(
        ch,
        '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}'
    )
}

fn is_cjk_char(ch: char) -> bool {
    is_kana(ch) || is_hangul(ch) || is_han(ch)
}

#[derive(Default)]
struct ScriptCounts {
    kana: usize,
    hangul: usize,
    han: usize,
    latin: usize,
}

fn script_counts(text: &str) -> ScriptCounts {
    let mut counts = ScriptCounts::default();
    for ch in text.chars() {
        if is_kana(ch) {
            counts.kana += 1;
        } else if is_hangul(ch) {
            counts.hangul += 1;
        } else if is_han(ch) {
            counts.han += 1;
        } else if ch.is_alphabetic() {
            counts.latin += 1;
        }
    }
    counts
}

/// Strong script evidence: kana is uniquely Japanese and hangul uniquely Korean. Han alone
/// is shared by Japanese and Chinese, so it returns `None` and awaits detection/declaration.
fn script_language_hint(text: &str) -> Option<&'static str> {
    let counts = script_counts(text);
    if counts.kana == 0 && counts.hangul == 0 {
        return None;
    }
    if counts.hangul > counts.kana {
        Some("ko")
    } else {
        Some("ja")
    }
}

fn primary_language(code: &str) -> String {
    code.trim()
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn same_language_code(left: &str, right: &str) -> bool {
    let left_primary = primary_language(left);
    !left_primary.is_empty() && left_primary == primary_language(right)
}

fn is_cjk_language(code: &str) -> bool {
    matches!(
        primary_language(code).as_str(),
        "ja" | "zh" | "ko" | "yue" | "wuu" | "nan" | "hak"
    )
}

fn detected_matches_script(plain: &str, detected: &str) -> bool {
    let counts = script_counts(plain);
    let primary = primary_language(detected);
    if counts.kana > 0 || counts.hangul > 0 {
        return if counts.hangul > counts.kana {
            primary == "ko"
        } else {
            primary == "ja"
        };
    }
    if counts.han > 0 {
        return is_cjk_language(&primary);
    }
    !is_cjk_language(&primary)
}

fn normalize_comparable(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn normalized_equivalent(left: &str, right: &str) -> bool {
    normalize_comparable(left) == normalize_comparable(right)
}

/// A provider sometimes drops the CJK tail behind an ASCII token (`C109新刊...` -> `C109`).
/// Compare Unicode characters directly so concise valid translations such as `こんにちは`
/// -> `Hello` are not mistaken for truncation.
fn looks_truncated(src: &str, candidate: &str) -> bool {
    let src_len = src.trim().chars().count();
    let candidate_len = candidate.trim().chars().count();
    if src_len < 8 || candidate_len == 0 {
        return false;
    }
    src.chars().any(is_cjk_char) && candidate_len * 10 < src_len * 7
}

fn candidate_matches_target(candidate: &str, target: &str) -> bool {
    let counts = script_counts(candidate);
    let cjk = counts.kana + counts.hangul + counts.han;
    match primary_language(target).as_str() {
        "ja" => {
            if counts.hangul > counts.kana + counts.han {
                return false;
            }
            let japanese = counts.kana + counts.han;
            if japanese == 0 && counts.latin > 0 {
                return false;
            }
            counts.latin <= japanese * 2
        }
        "ko" => {
            if counts.kana + counts.han > counts.hangul {
                return false;
            }
            if counts.hangul == 0 && counts.latin > 0 {
                return false;
            }
            counts.latin <= counts.hangul * 2
        }
        "zh" | "yue" | "wuu" | "nan" | "hak" => {
            if counts.kana > counts.han {
                return false;
            }
            if counts.han == 0 && counts.latin > 0 {
                return false;
            }
            counts.latin <= counts.han * 2
        }
        _ => {
            // Non-CJK target (e.g. English): reject output still predominantly drawn from
            // CJK source script, which is the signature of an untranslated result.
            if cjk > 0 && cjk >= counts.latin {
                return false;
            }
            true
        }
    }
}

fn candidate_is_usable(src: &str, candidate: &str, target: &str) -> bool {
    !candidate.is_empty()
        && !is_hallucinated_translation(src, candidate)
        && is_sane_candidate(src, candidate)
        && !normalized_equivalent(src, candidate)
        && candidate_matches_target(candidate, target)
}

fn is_sane_candidate(src: &str, cand: &str) -> bool {
    let c = cand.trim();
    if c.is_empty() || c.chars().count() > (src.chars().count() * 5).max(80) {
        return false;
    }
    let words: Vec<String> = c.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.len() >= 8 {
        let unique: std::collections::HashSet<&str> = words.iter().map(String::as_str).collect();
        if unique.len() * 2 < words.len() {
            return false;
        }
    }
    !words.windows(3).any(|w| w[0] == w[1] && w[1] == w[2])
}

fn is_hallucinated_translation(src: &str, out: &str) -> bool {
    const TEMPLATE_TOKENS: [&str; 6] = ["{{{", "}}}", "{{", "}}", "%{", "${"];
    if TEMPLATE_TOKENS
        .iter()
        .any(|tok| out.contains(tok) && !src.contains(tok))
    {
        return true;
    }
    if !src.contains('<')
        && out
            .as_bytes()
            .windows(2)
            .any(|w| w[0] == b'<' && (w[1].is_ascii_alphabetic() || w[1] == b'/'))
    {
        return true;
    }
    if !src.contains('.') && has_dot_identifier_path(out) {
        return true;
    }
    false
}

fn has_dot_identifier_path(s: &str) -> bool {
    s.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
        .any(|token| {
            let segs: Vec<&str> = token.trim_matches('.').split('.').collect();
            if segs.len() < 3 {
                return false;
            }
            segs.iter().all(|seg| {
                let mut bytes = seg.bytes();
                match bytes.next() {
                    Some(first) => {
                        (first.is_ascii_alphabetic() || first == b'_')
                            && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    }
                    None => false,
                }
            }) && segs.iter().any(|seg| seg.len() >= 2)
        })
}

fn strip_decorative_symbols(s: &str) -> String {
    let filtered: String = s
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{200D}'
                    | '\u{FE0E}'
                    | '\u{FE0F}'
                    | '\u{2600}'..='\u{27BF}'
                    | '\u{2B50}'
                    | '\u{2B55}'
                    | '\u{1F300}'..='\u{1FAFF}'
                    | '～'
                    | '〜'
            )
        })
        .collect();
    filtered.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn pick_best_candidate(src: &str, primary: &str, alts: &[String], target: &str) -> Option<String> {
    let primary_t = primary.trim();
    let primary_usable = candidate_is_usable(src, primary_t, target);
    if primary_usable && !looks_truncated(src, primary_t) {
        return Some(primary_t.to_owned());
    }
    let mut best: Option<&str> = None;
    let mut best_len = 0usize;
    if primary_usable {
        best = Some(primary_t);
        best_len = primary_t.chars().count();
    }
    for alt in alts {
        let candidate = alt.trim();
        if !candidate_is_usable(src, candidate, target) {
            continue;
        }
        let length = candidate.chars().count();
        if best.is_none() || length > best_len {
            best = Some(candidate);
            best_len = length;
        }
    }
    best.map(str::to_owned)
}

fn split_leading_ascii_token(src: &str) -> Option<(&str, &str)> {
    let trimmed = src.trim();
    let end = trimmed
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        .count();
    if end == 0 {
        return None;
    }
    let prefix = &trimmed[..end];
    if !prefix.bytes().any(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let tail = trimmed[end..].trim();
    if tail.chars().filter(|&c| is_cjk_char(c)).count() >= 4 {
        Some((prefix, tail))
    } else {
        None
    }
}

fn plain_html(text: &str) -> String {
    let escaped = escape_html_text(text);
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

const INTERACTIVE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
const PREVIEW_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(3600);
const CACHE_MAX_ENTRIES: usize = 2000;
/// Minimum provider confidence (on a 0..=100 scale) accepted for language detection.
const MIN_DETECT_CONFIDENCE: f64 = 50.0;

fn translate_semaphore() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(2))
}

fn preview_translate_semaphore() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(1))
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

fn translate_cache_key(
    source: &str,
    target: &str,
    format: &str,
    text: &str,
    spoiler: Option<&str>,
) -> String {
    format!(
        "{source}\0{target}\0{format}\0{text}\0{}",
        spoiler.unwrap_or_default()
    )
}

/// Only real translations are cached; skipped/no-op replies must not pin an untranslated
/// result in front of a later provider recovery.
fn cache_response(cache_key: String, response: &TranslateResponse) {
    if response.translated {
        cache_put(cache_key, response.clone());
    }
}

fn cache_put(key: String, value: TranslateResponse) {
    let Ok(mut guard) = translate_cache().lock() else {
        return;
    };
    let now = std::time::Instant::now();
    if guard.len() >= CACHE_MAX_ENTRIES {
        guard.retain(|_, (inserted_at, _)| now.duration_since(*inserted_at) < CACHE_TTL);
        if guard.len() >= CACHE_MAX_ENTRIES
            && let Some(oldest_key) = guard
                .iter()
                .min_by_key(|(_, (t, _))| *t)
                .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest_key);
        }
    }
    guard.insert(key, (now, value));
}

#[derive(Deserialize)]
struct DetectEntry {
    language: String,
    #[serde(default)]
    confidence: f64,
}

/// LibreTranslate normally reports confidence on a 0..=100 scale, but accept a 0..=1
/// provider build as well by scaling fractional scores up.
fn confidence_scale(confidences: impl IntoIterator<Item = f64>) -> f64 {
    if confidences.into_iter().any(|confidence| confidence > 1.0) {
        1.0
    } else {
        100.0
    }
}

async fn detect_language(
    client: &reqwest::Client,
    translate_url: &str,
    plain: &str,
) -> Option<String> {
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
    let scale = confidence_scale(entries.iter().map(|entry| entry.confidence));
    entries
        .into_iter()
        .filter(|entry| {
            language_code(&entry.language)
                && entry.confidence > 0.0
                && entry.confidence * scale >= MIN_DETECT_CONFIDENCE
        })
        .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
        .map(|entry| entry.language)
}

#[cfg(test)]
#[path = "translate_tests.rs"]
mod tests;
