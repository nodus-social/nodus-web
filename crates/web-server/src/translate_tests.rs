use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};

use super::{
    MAX_SPOILER_CHARS, MAX_TEXT_CHARS, Piece, TranslateRequest, is_hallucinated_translation,
    language_code, pick_best_candidate, plain_html, split_cjk_sentences, strip_decorative_symbols,
    tokenize_pieces, translate, translate_fragment,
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
        aio_url: None,
        aio_probe: crate::aio::AioProbeState::new(),
        hydrate_url: None,
    })
}

async fn spawn_mock_translate<F>(handler: F) -> String
where
    F: Fn(Value) -> Value + Send + Sync + 'static,
{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handler = Arc::new(handler);
    let app = Router::new().route(
        "/translate",
        post(move |Json(payload): Json<Value>| {
            let handler = Arc::clone(&handler);
            async move { Json(handler(payload)) }
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}/translate")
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

#[test]
fn tokenize_pieces_preserves_br_and_anchor_on_failing_post() {
    let anchor = r#"<a href="https://www.dlsite.com/maniax/announce/=/product_id/RJ01807827.html" target="_blank" rel="nofollow noopener noreferrer">https://www.dlsite.com/maniax/announce/=/product_id/RJ01807827.html</a>"#;
    let post = format!(
        "C109新刊サンプルです！<br>3日目東7K32-aです！<br>DLsite様でも出ますのでよければ！<br>{anchor}"
    );
    let pieces = tokenize_pieces(&post, true);
    assert_eq!(
        pieces,
        vec![
            Piece::Text("C109新刊サンプルです！".to_owned()),
            Piece::Literal {
                text: "<br>".to_owned(),
                is_markup: true,
            },
            Piece::Text("3日目東7K32-aです！".to_owned()),
            Piece::Literal {
                text: "<br>".to_owned(),
                is_markup: true,
            },
            Piece::Text("DLsite様でも出ますのでよければ！".to_owned()),
            Piece::Literal {
                text: "<br>".to_owned(),
                is_markup: true,
            },
            Piece::Literal {
                text: anchor.to_owned(),
                is_markup: true,
            },
        ]
    );
}

#[test]
fn split_cjk_sentences_splits_outside_quotes_only() {
    assert_eq!(
        split_cjk_sentences("今日はYouTubeで動画を見ました！とても楽しかったです。"),
        vec!["今日はYouTubeで動画を見ました！", "とても楽しかったです。"]
    );
    assert_eq!(
        split_cjk_sentences("DLsite様でも出ますのでよければ！よろしくお願いします！"),
        vec!["DLsite様でも出ますのでよければ！", "よろしくお願いします！"]
    );
    assert_eq!(
        split_cjk_sentences("「こんにちは！元気？」と言った"),
        vec!["「こんにちは！元気？」と言った"]
    );
    assert_eq!(
        split_cjk_sentences("すごい！？本当に。"),
        vec!["すごい！？", "本当に。"]
    );
}

#[test]
fn pick_best_candidate_recovers_truncated_and_rejects_hallucinations() {
    assert_eq!(
        pick_best_candidate(
            "C109新刊サンプルです！",
            "C109",
            &["C109 NEW RELEASE".to_owned(), "C109 NEW SAMPLE".to_owned(),],
        ),
        "C109 NEW RELEASE"
    );
    assert_eq!(
        pick_best_candidate(
            "DLsite様でも出ますのでよければ！",
            "DLsite",
            &["DLsite ".to_owned(), "DLsite is also available".to_owned(),],
        ),
        "DLsite is also available"
    );
    assert_eq!(
        pick_best_candidate(
            "Discordで話しましょう！",
            "Discord",
            &[
                "Let's talk with Discord".to_owned(),
                "Let’s talk with Discord".to_owned(),
            ],
        ),
        "Let's talk with Discord"
    );

    // Non-truncated translations keep the primary beam.
    assert_eq!(
        pick_best_candidate(
            "3日目東7K32-aです！",
            "Day 3 East 7K32-a",
            &["Day 3 East 7K32-a extra words".to_owned()],
        ),
        "Day 3 East 7K32-a"
    );
    assert_eq!(
        pick_best_candidate(
            "基本一次創作",
            "Basic primary creation",
            &["Basic primary creation much longer alternative".to_owned()],
        ),
        "Basic primary creation"
    );
    assert_eq!(
        pick_best_candidate(
            "とても楽しかったです。",
            "It was very fun。",
            &["It was very very nice and lovely indeed。".to_owned()],
        ),
        "It was very fun。"
    );
    assert_eq!(
        pick_best_candidate(
            "Bonjour tout le monde ! C109 est un événement incroyable.",
            "Hello, everybody! C109 is an incredible event.",
            &["Hello, everybody! C109 is a truly incredible event indeed.".to_owned()],
        ),
        "Hello, everybody! C109 is an incredible event."
    );

    // Repetitive and oversized alternatives are rejected.
    assert_eq!(
        pick_best_candidate(
            "C109新刊サンプルです！",
            "C109",
            &[
                "the the the the the the the the".to_owned(),
                "x".repeat(200),
            ],
        ),
        "C109"
    );
}

#[tokio::test]
async fn translate_fragment_recovers_failing_post_via_alternatives() {
    let seen_queries = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_clone = Arc::clone(&seen_queries);
    let endpoint = spawn_mock_translate(move |payload| {
        seen_clone.lock().unwrap().push(payload.clone());
        assert_eq!(payload["format"], "text");
        assert_eq!(payload["alternatives"], 3);
        json!({
            "translatedText": ["C109", "Day 3 East 7K32-a", "DLsite"],
            "alternatives": [
                ["C109 NEW RELEASE", "C109 NEW SAMPLE"],
                ["Day 3East 7K32-a"],
                ["DLsite ", "DLsite is also available"]
            ],
            "detectedLanguage": [
                {"language": "ja", "confidence": 95.0},
                {"language": "ja", "confidence": 95.0},
                {"language": "ja", "confidence": 95.0}
            ]
        })
    })
    .await;

    let anchor = r#"<a href="https://www.dlsite.com/maniax/announce/=/product_id/RJ01807827.html" target="_blank" rel="nofollow noopener noreferrer">https://www.dlsite.com/maniax/announce/=/product_id/RJ01807827.html</a>"#;
    let post = format!(
        "C109新刊サンプルです！<br>3日目東7K32-aです！<br>DLsite様でも出ますのでよければ！<br>{anchor}"
    );
    let client = reqwest::Client::new();
    let (out, detected) = translate_fragment(&client, &endpoint, &post, "auto", "en", true)
        .await
        .unwrap();

    assert_eq!(detected.as_deref(), Some("ja"));
    assert_eq!(
        out,
        format!("C109 NEW RELEASE<br>Day 3 East 7K32-a<br>DLsite is also available<br>{anchor}")
    );
    assert_eq!(seen_queries.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn translate_fragment_retries_stubborn_leading_ascii_cjk_tail() {
    let calls = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let calls_clone = Arc::clone(&calls);
    let endpoint = spawn_mock_translate(move |payload| {
        let q: Vec<String> = serde_json::from_value(payload["q"].clone()).unwrap();
        let mut guard = calls_clone.lock().unwrap();
        let pass = guard.len();
        guard.push(q.clone());
        if pass == 0 {
            json!({
                "translatedText": ["FOOBAR"],
                "alternatives": [["FOOBAR", "FOOBAR"]]
            })
        } else {
            assert_eq!(q, vec!["新刊サンプルです！".to_owned()]);
            json!({
                "translatedText": ["New release sample!"],
                "alternatives": [[]]
            })
        }
    })
    .await;

    let client = reqwest::Client::new();
    let (out, _) = translate_fragment(
        &client,
        &endpoint,
        "FOOBAR新刊サンプルです！",
        "ja",
        "en",
        true,
    )
    .await
    .unwrap();
    assert_eq!(out, "FOOBAR New release sample!");
    assert_eq!(calls.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn translate_fragment_decodes_entities_and_preserves_spoiler_shortcodes() {
    let endpoint = spawn_mock_translate(move |payload| {
        let q: Vec<String> = serde_json::from_value(payload["q"].clone()).unwrap();
        if q.len() == 1 && q[0] == "A & B < C" {
            json!({
                "translatedText": ["A & B < C translated"],
                "alternatives": [[]]
            })
        } else {
            json!({
                "translatedText": q.iter().map(|s| format!("EN:{s}")).collect::<Vec<_>>(),
                "alternatives": q.iter().map(|_| json!([])).collect::<Vec<_>>()
            })
        }
    })
    .await;

    let client = reqwest::Client::new();
    let (html_out, _) = translate_fragment(
        &client,
        &endpoint,
        "<p>A &amp; B &lt; C</p>",
        "ja",
        "en",
        true,
    )
    .await
    .unwrap();
    assert_eq!(html_out, "<p>A &amp; B &lt; C translated</p>");

    let (spoiler_out, _) = translate_fragment(
        &client,
        &endpoint,
        "ネタバレ :blob_cat: 注意",
        "ja",
        "en",
        false,
    )
    .await
    .unwrap();
    assert_eq!(spoiler_out, "EN:ネタバレ :blob_cat: EN:注意");
    assert!(!spoiler_out.contains("<span"));
}

#[tokio::test]
async fn translate_preview_returns_immediately_when_preview_permit_is_busy() {
    let _permit = super::preview_translate_semaphore()
        .try_acquire()
        .expect("preview semaphore has one permit");
    let err = super::translate_preview("こんにちは、busy-test-unique-text", None, Some("ja"), "en")
        .await
        .expect_err("busy preview semaphore should reject immediately");
    assert_eq!(err, "Translation preview is busy.");
}

#[test]
fn is_hallucinated_translation_catches_templates_tags_and_paths() {
    assert!(is_hallucinated_translation(
        "お品書きよ～ん❤",
        "{{{ data.variation.availability }}}"
    ));
    assert!(is_hallucinated_translation("こんにちは", "{{foo}}"));
    assert!(is_hallucinated_translation("こんにちは", "%{name}"));
    assert!(is_hallucinated_translation("こんにちは", "${var}"));
    assert!(is_hallucinated_translation("こんにちは", "<div>oops</div>"));
    assert!(is_hallucinated_translation("こんにちは", "</span>"));
    assert!(is_hallucinated_translation(
        "お品書き",
        "data.variation.availability"
    ));

    // Normal translations and cases where the source already contains those tokens are allowed.
    assert!(!is_hallucinated_translation(
        "お品書きよ～ん❤",
        "Here's the menu!"
    ));
    assert!(!is_hallucinated_translation("2 < 3", "2 < 3 is true"));
    assert!(!is_hallucinated_translation("a < b", "a < b is true"));
    assert!(!is_hallucinated_translation("Use {{foo}}", "Use {{foo}}"));
    assert!(!is_hallucinated_translation(
        "Use data.variation.availability",
        "Use data.variation.availability"
    ));
    assert!(!is_hallucinated_translation("アメリカ", "From the U.S.A."));
    assert!(!is_hallucinated_translation("バージョン", "Version 1.2.3"));
}

#[test]
fn pick_best_candidate_skips_hallucinated_primary_and_alts() {
    assert_eq!(
        pick_best_candidate(
            "お品書きよ～ん❤",
            "{{{ data.variation.availability }}}",
            &[
                "{{bad}}".to_owned(),
                "Here is the menu!".to_owned(),
                "<div>also bad</div>".to_owned(),
            ],
        ),
        "Here is the menu!"
    );

    // When primary is hallucinated and no alternative is valid, return primary so the
    // retry pass in translate_compiled detects it and retries / falls back to src.
    assert_eq!(
        pick_best_candidate(
            "お品書きよ～ん❤",
            "{{{ data.variation.availability }}}",
            &["{{still_bad}}".to_owned()],
        ),
        "{{{ data.variation.availability }}}"
    );

    // When primary is short and valid, hallucinated alternatives are skipped.
    assert_eq!(
        pick_best_candidate(
            "C109新刊サンプルです！",
            "C109",
            &[
                "{{{ data.variation.availability }}}".to_owned(),
                "C109 new sample".to_owned(),
            ],
        ),
        "C109 new sample"
    );
}

#[test]
fn strip_decorative_symbols_removes_pictographs_and_wave_dashes() {
    assert_eq!(strip_decorative_symbols("お品書きよ～ん❤"), "お品書きよん");
    assert_eq!(
        strip_decorative_symbols("  hello  ♡ ★ ☆ ♪ 〜  world \u{FE0F}\u{200D}🎉  "),
        "hello world"
    );
}

#[tokio::test]
async fn translate_fragment_retries_hallucination_with_cleaned_source_and_ja() {
    let calls = Arc::new(Mutex::new(Vec::<(String, Vec<String>)>::new()));
    let calls_clone = Arc::clone(&calls);
    let endpoint = spawn_mock_translate(move |payload| {
        let source = payload["source"].as_str().unwrap().to_owned();
        let q: Vec<String> = serde_json::from_value(payload["q"].clone()).unwrap();
        let mut guard = calls_clone.lock().unwrap();
        let pass = guard.len();
        guard.push((source.clone(), q.clone()));
        if pass == 0 {
            json!({
                "translatedText": ["{{{ data.variation.availability }}}"],
                "alternatives": [["{{nope}}"]]
            })
        } else {
            assert_eq!(source, "ja");
            assert_eq!(q, vec!["お品書きよん".to_owned()]);
            json!({
                "translatedText": ["It's the menu!"],
                "alternatives": [[]]
            })
        }
    })
    .await;

    let client = reqwest::Client::new();
    let (out, _) = translate_fragment(&client, &endpoint, "お品書きよ～ん❤", "auto", "en", false)
        .await
        .unwrap();
    assert_eq!(out, "It's the menu!");
    assert_eq!(calls.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn translate_fragment_falls_back_to_source_when_retry_also_hallucinates() {
    let calls = Arc::new(Mutex::new(0usize));
    let calls_clone = Arc::clone(&calls);
    let endpoint = spawn_mock_translate(move |_payload| {
        *calls_clone.lock().unwrap() += 1;
        json!({
            "translatedText": ["{{{ data.variation.availability }}}"],
            "alternatives": [["<div>still garbage</div>"]]
        })
    })
    .await;

    let client = reqwest::Client::new();
    let (out, _) = translate_fragment(&client, &endpoint, "お品書きよ～ん❤", "auto", "en", false)
        .await
        .unwrap();
    assert_eq!(out, "お品書きよ～ん❤");
    assert_eq!(*calls.lock().unwrap(), 2);
}
