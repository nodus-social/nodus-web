use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;

use super::{
    MAX_SPOILER_CHARS, MAX_TEXT_CHARS, TranslateRequest, language_code, plain_html, translate,
};

fn test_app() -> Arc<crate::App> {
    Arc::new(crate::App {
        sessions: Arc::new(crate::session::Sessions::load(None)),
        assets: std::sync::RwLock::new(crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        }),
        dist: PathBuf::from("/nonexistent"),
    })
}

#[test]
fn language_codes_are_narrow() {
    assert!(language_code("en"));
    assert!(language_code("pt-BR"));
    assert!(!language_code("en; DROP TABLE"));
    assert!(!language_code(""));
}

#[test]
fn plain_text_becomes_paragraphs_without_markup() {
    assert_eq!(plain_html("one\ntwo < 3"), "<p>one<br>two &lt; 3</p>");
}

#[test]
fn translated_html_is_sanitized_with_shared_allowlist() {
    let translated = "<p>bonjour</p><img src=x onerror=\"alert(1)\"><script>steal()</script>";
    let sanitized = super::html::body(translated);
    assert!(sanitized.contains("<p>bonjour</p>"), "{sanitized}");
    assert!(!sanitized.contains("onerror"), "{sanitized}");
    assert!(!sanitized.contains("<script"), "{sanitized}");
}

#[tokio::test]
async fn oversized_spoiler_is_rejected_before_translation() {
    let request = TranslateRequest {
        text: "hello".to_owned(),
        spoiler: Some("x".repeat(MAX_SPOILER_CHARS + 1)),
        source: Some("en".to_owned()),
        target: Some("fr".to_owned()),
    };
    let response = translate(State(test_app()), axum::Json(request)).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn oversized_post_body_is_rejected_before_translation() {
    let request = TranslateRequest {
        text: "x".repeat(MAX_TEXT_CHARS + 1),
        spoiler: None,
        source: Some("en".to_owned()),
        target: Some("fr".to_owned()),
    };
    let response = translate(State(test_app()), axum::Json(request)).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}
