use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};

use super::{
    MAX_SPOILER_CHARS, MAX_TEXT_CHARS, Piece, TranslateRequest, TranslateResponse, cache_get,
    cache_response, call_batch, detect_language, is_hallucinated_translation, language_code,
    pick_best_candidate, plain_html, resolve_source, run_upstream, script_language_hint,
    split_cjk_sentences, strip_decorative_symbols, tokenize_pieces, translate, translate_cache_key,
    translate_fragment,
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

async fn spawn_mock_provider<F, D>(translate_handler: F, detect_handler: D) -> String
where
    F: Fn(Value) -> Value + Send + Sync + 'static,
    D: Fn(Value) -> Value + Send + Sync + 'static,
{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let translate_handler = Arc::new(translate_handler);
    let detect_handler = Arc::new(detect_handler);
    let app = Router::new()
        .route(
            "/translate",
            post(move |Json(payload): Json<Value>| {
                let handler = Arc::clone(&translate_handler);
                async move { Json(handler(payload)) }
            }),
        )
        .route(
            "/detect",
            post(move |Json(payload): Json<Value>| {
                let handler = Arc::clone(&detect_handler);
                async move { Json(handler(payload)) }
            }),
        );
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}/translate")
}

async fn spawn_mock_translate<F>(handler: F) -> String
where
    F: Fn(Value) -> Value + Send + Sync + 'static,
{
    spawn_mock_provider(handler, |_| json!([])).await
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
            "en",
        )
        .as_deref(),
        Some("C109 NEW RELEASE")
    );
    assert_eq!(
        pick_best_candidate(
            "DLsite様でも出ますのでよければ！",
            "DLsite",
            &["DLsite ".to_owned(), "DLsite is also available".to_owned(),],
            "en",
        )
        .as_deref(),
        Some("DLsite is also available")
    );
    assert_eq!(
        pick_best_candidate(
            "Discordで話しましょう！",
            "Discord",
            &[
                "Let's talk with Discord".to_owned(),
                "Let’s talk with Discord".to_owned(),
            ],
            "en",
        )
        .as_deref(),
        Some("Let's talk with Discord")
    );

    // Non-truncated translations keep the primary beam.
    assert_eq!(
        pick_best_candidate(
            "3日目東7K32-aです！",
            "Day 3 East 7K32-a",
            &["Day 3 East 7K32-a extra words".to_owned()],
            "en",
        )
        .as_deref(),
        Some("Day 3 East 7K32-a")
    );
    assert_eq!(
        pick_best_candidate(
            "基本一次創作",
            "Basic primary creation",
            &["Basic primary creation much longer alternative".to_owned()],
            "en",
        )
        .as_deref(),
        Some("Basic primary creation")
    );
    assert_eq!(
        pick_best_candidate(
            "とても楽しかったです。",
            "It was very fun。",
            &["It was very very nice and lovely indeed。".to_owned()],
            "en",
        )
        .as_deref(),
        Some("It was very fun。")
    );
    assert_eq!(
        pick_best_candidate(
            "Bonjour tout le monde ! C109 est un événement incroyable.",
            "Hello, everybody! C109 is an incredible event.",
            &["Hello, everybody! C109 is a truly incredible event indeed.".to_owned()],
            "en",
        )
        .as_deref(),
        Some("Hello, everybody! C109 is an incredible event.")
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
            "en",
        )
        .as_deref(),
        Some("C109")
    );
}

#[test]
fn pick_best_candidate_rejects_source_equal_and_source_script_output() {
    // A concise valid translation must not be rejected as suspiciously short.
    assert_eq!(
        pick_best_candidate("こんにちは", "Hello", &[], "en").as_deref(),
        Some("Hello")
    );
    // Never return the unchanged source as if it were translated.
    assert_eq!(
        pick_best_candidate("こんにちは", "こんにちは", &["Hello".to_owned()], "en",).as_deref(),
        Some("Hello")
    );
    assert_eq!(
        pick_best_candidate("ありがとうQZ", "ありがとうQZ", &[], "en"),
        None
    );
    assert_eq!(
        pick_best_candidate("さようならQZ", "さようならQZ", &[], "en"),
        None
    );
    assert_eq!(
        pick_best_candidate("東方Projectの新作です", "東方Projectの新作です", &[], "en"),
        None
    );
    // A source-script primary loses to a target-script alternative.
    assert_eq!(
        pick_best_candidate("こんにちは", "こんにちはです", &["Hello".to_owned()], "en",)
            .as_deref(),
        Some("Hello")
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
            let translated: Vec<String> = q
                .iter()
                .map(|segment| match segment.as_str() {
                    "ネタバレ" => "Spoilers".to_owned(),
                    "注意" => "Caution".to_owned(),
                    other => format!("EN:{other}"),
                })
                .collect();
            json!({
                "translatedText": translated,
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
    assert_eq!(spoiler_out, "Spoilers :blob_cat: Caution");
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
            "en",
        )
        .as_deref(),
        Some("Here is the menu!")
    );

    // When primary is hallucinated and no alternative is valid, signal no candidate so the
    // retry pass in translate_compiled retries or falls back to the source.
    assert_eq!(
        pick_best_candidate(
            "お品書きよ～ん❤",
            "{{{ data.variation.availability }}}",
            &["{{still_bad}}".to_owned()],
            "en",
        ),
        None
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
            "en",
        )
        .as_deref(),
        Some("C109 new sample")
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

#[test]
fn script_hints_identify_japanese_and_korean_and_compare_primary_subtags() {
    assert_eq!(script_language_hint("こんにちは"), Some("ja"));
    assert_eq!(script_language_hint("ありがとうQZ"), Some("ja"));
    assert_eq!(script_language_hint("東方Projectの新作です"), Some("ja"));
    assert_eq!(script_language_hint("안녕하세요"), Some("ko"));
    assert_eq!(script_language_hint("日本語"), None);
    assert!(super::same_language_code("zh-Hans", "zh"));
    assert!(super::same_language_code("en-US", "en"));
    assert!(!super::same_language_code("ko", "ja"));
}

#[test]
fn precheck_skips_same_language_unless_script_contradicts_it() {
    assert_eq!(super::precheck_source("Hello", "en"), Some("en".to_owned()));
    assert_eq!(
        super::precheck_source("こんにちは", "en"),
        Some("ja".to_owned())
    );
    assert_eq!(super::precheck_source("日本語", "en"), None);
}

#[tokio::test]
async fn resolve_source_prefers_script_evidence_and_confident_detection() {
    let detect_calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let detect_calls_clone = Arc::clone(&detect_calls);
    let endpoint = spawn_mock_provider(
        move |_payload| json!({ "translatedText": [], "alternatives": [] }),
        move |payload| {
            let q = payload["q"].as_str().unwrap().to_owned();
            detect_calls_clone.lock().unwrap().push(q.clone());
            match q.as_str() {
                "中文" => json!([{ "language": "zh-Hans", "confidence": 95.0 }]),
                "Bonjour" => json!([{ "language": "fr", "confidence": 92.0 }]),
                "日本語" => json!([{ "language": "en", "confidence": 13.0 }]),
                _ => json!([]),
            }
        },
    )
    .await;
    let client = reqwest::Client::new();

    assert_eq!(
        resolve_source(&client, &endpoint, "ko", "こんにちは").await,
        "ja"
    );
    assert_eq!(
        resolve_source(&client, &endpoint, "ja", "안녕하세요").await,
        "ko"
    );
    assert_eq!(
        resolve_source(&client, &endpoint, "zh", "日本語").await,
        "zh"
    );
    assert_eq!(
        resolve_source(&client, &endpoint, "auto", "日本語").await,
        "auto"
    );
    assert_eq!(
        resolve_source(&client, &endpoint, "auto", "中文").await,
        "zh-Hans"
    );
    assert_eq!(
        resolve_source(&client, &endpoint, "auto", "Bonjour").await,
        "fr"
    );
    assert_eq!(
        resolve_source(&client, &endpoint, "en", "日本語").await,
        "auto"
    );
    // Kana/hangul script hints and Han declarations resolve without calling /detect.
    assert_eq!(
        detect_calls.lock().unwrap().as_slice(),
        ["日本語", "中文", "Bonjour", "日本語"]
    );
}

#[tokio::test]
async fn detect_language_rejects_low_confidence_scores() {
    let endpoint = spawn_mock_provider(
        move |_payload| json!({}),
        move |payload| match payload["q"].as_str().unwrap() {
            "low" => json!([
                { "language": "en", "confidence": 10.0 },
                { "language": "zh-Hans", "confidence": 13.0 }
            ]),
            "fractional" => json!([{ "language": "ja", "confidence": 0.95 }]),
            "high" => json!([{ "language": "ja", "confidence": 95.0 }]),
            _ => json!([]),
        },
    )
    .await;
    let client = reqwest::Client::new();
    assert_eq!(detect_language(&client, &endpoint, "low").await, None);
    assert_eq!(
        detect_language(&client, &endpoint, "fractional")
            .await
            .as_deref(),
        Some("ja")
    );
    assert_eq!(
        detect_language(&client, &endpoint, "high").await.as_deref(),
        Some("ja")
    );
}

#[tokio::test]
async fn call_batch_picks_most_confident_or_majority_detected_language() {
    let endpoint = spawn_mock_translate(move |payload| {
        let q: Vec<String> = serde_json::from_value(payload["q"].clone()).unwrap();
        match q.first().map(String::as_str) {
            Some("conf") => json!({
                "translatedText": ["x"],
                "detectedLanguage": [
                    { "language": "en", "confidence": 10.0 },
                    { "language": "ja", "confidence": 95.0 },
                    { "language": "en", "confidence": 20.0 }
                ]
            }),
            Some("major") => json!({
                "translatedText": ["x"],
                "detectedLanguage": [
                    { "language": "ja" },
                    { "language": "en" },
                    { "language": "ja" }
                ]
            }),
            Some("low") => json!({
                "translatedText": ["x"],
                "detectedLanguage": [
                    { "language": "en", "confidence": 10.0 },
                    { "language": "zh-Hans", "confidence": 13.0 }
                ]
            }),
            _ => json!({ "translatedText": ["x"] }),
        }
    })
    .await;
    let client = reqwest::Client::new();
    let (_, _, conf) = call_batch(&client, &endpoint, &["conf".to_owned()], "auto", "en")
        .await
        .unwrap();
    assert_eq!(conf.as_deref(), Some("ja"));
    let (_, _, major) = call_batch(&client, &endpoint, &["major".to_owned()], "auto", "en")
        .await
        .unwrap();
    assert_eq!(major.as_deref(), Some("ja"));
    let (_, _, low) = call_batch(&client, &endpoint, &["low".to_owned()], "auto", "en")
        .await
        .unwrap();
    assert_eq!(low, None);
}

#[tokio::test]
async fn run_upstream_translates_japanese_korean_and_overrides_wrong_declared_source() {
    let seen = Arc::new(Mutex::new(Vec::<(String, Vec<String>)>::new()));
    let seen_clone = Arc::clone(&seen);
    let endpoint = spawn_mock_provider(
        move |payload| {
            let source = payload["source"].as_str().unwrap().to_owned();
            let q: Vec<String> = serde_json::from_value(payload["q"].clone()).unwrap();
            seen_clone.lock().unwrap().push((source, q.clone()));
            let translated: Vec<String> = q
                .iter()
                .map(|segment| match segment.as_str() {
                    "こんにちは" => "Hello",
                    "ありがとうQZ" => "Thanks QZ",
                    "안녕하세요" => "Hello",
                    "東方Projectの新作です" => "New Touhou Project work",
                    _ => "translated",
                })
                .map(str::to_owned)
                .collect();
            let alternatives: Vec<Vec<String>> = q.iter().map(|_| Vec::new()).collect();
            json!({ "translatedText": translated, "alternatives": alternatives })
        },
        move |_payload| panic!("script-confident text must not call /detect"),
    )
    .await;
    let client = reqwest::Client::new();

    let greeting = run_upstream(&client, &endpoint, "こんにちは", None, "auto", "en")
        .await
        .unwrap();
    assert!(greeting.translated);
    assert!(greeting.content.contains("Hello"), "{}", greeting.content);
    assert_eq!(greeting.detected_language.as_deref(), Some("ja"));

    let thanks = run_upstream(&client, &endpoint, "ありがとうQZ", None, "ko", "en")
        .await
        .unwrap();
    assert!(thanks.translated);
    assert!(thanks.content.contains("Thanks QZ"), "{}", thanks.content);
    assert_eq!(thanks.detected_language.as_deref(), Some("ja"));

    let korean = run_upstream(&client, &endpoint, "안녕하세요", None, "ja", "en")
        .await
        .unwrap();
    assert!(korean.translated);
    assert_eq!(korean.detected_language.as_deref(), Some("ko"));

    let touhou = run_upstream(
        &client,
        &endpoint,
        "東方Projectの新作です",
        None,
        "auto",
        "en",
    )
    .await
    .unwrap();
    assert!(touhou.translated);
    assert!(touhou.content.contains("New Touhou Project work"));
    assert_eq!(touhou.detected_language.as_deref(), Some("ja"));

    let sources: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .map(|(source, _)| source.clone())
        .collect();
    assert_eq!(sources, ["ja", "ja", "ko", "ja"]);
}

#[tokio::test]
async fn run_upstream_marks_unchanged_source_as_skipped() {
    let endpoint = spawn_mock_provider(
        move |payload| json!({ "translatedText": payload["q"] }),
        move |_payload| panic!("script-confident text must not call /detect"),
    )
    .await;
    let client = reqwest::Client::new();
    for text in ["さようならQZ", "ありがとうQZ", "東方Projectの新作です"] {
        let response = run_upstream(&client, &endpoint, text, None, "auto", "en")
            .await
            .unwrap();
        assert!(!response.translated, "{text} was reported translated");
        assert!(response.content.contains(text), "{}", response.content);
        assert_eq!(response.detected_language.as_deref(), Some("ja"));
    }
}

#[tokio::test]
async fn run_upstream_skips_same_language_without_calling_upstream() {
    let calls = Arc::new(Mutex::new(0usize));
    let translate_calls = Arc::clone(&calls);
    let detect_calls = Arc::clone(&calls);
    let endpoint = spawn_mock_provider(
        move |_payload| {
            *translate_calls.lock().unwrap() += 1;
            json!({ "translatedText": ["unexpected"] })
        },
        move |_payload| {
            *detect_calls.lock().unwrap() += 1;
            json!([{ "language": "ja", "confidence": 95.0 }])
        },
    )
    .await;
    let client = reqwest::Client::new();

    let kana = run_upstream(&client, &endpoint, "こんにちは", None, "ja", "ja")
        .await
        .unwrap();
    assert!(!kana.translated);
    assert_eq!(kana.detected_language.as_deref(), Some("ja"));

    let latin = run_upstream(&client, &endpoint, "Hello", None, "en-US", "en")
        .await
        .unwrap();
    assert!(!latin.translated);
    assert_eq!(latin.detected_language.as_deref(), Some("en-US"));

    assert_eq!(*calls.lock().unwrap(), 0);
}

#[tokio::test]
async fn mixed_script_segments_use_per_segment_script_sources() {
    let seen = Arc::new(Mutex::new(Vec::<(String, Vec<String>)>::new()));
    let seen_clone = Arc::clone(&seen);
    let endpoint = spawn_mock_provider(
        move |payload| {
            let source = payload["source"].as_str().unwrap().to_owned();
            let q: Vec<String> = serde_json::from_value(payload["q"].clone()).unwrap();
            seen_clone.lock().unwrap().push((source, q.clone()));
            let translated: Vec<String> = q
                .iter()
                .map(|segment| match segment.as_str() {
                    "こんにちは。" => "Hello.",
                    other => other,
                })
                .map(str::to_owned)
                .collect();
            json!({ "translatedText": translated, "alternatives": [] })
        },
        move |_payload| panic!("mixed script resolution should not need /detect"),
    )
    .await;
    let client = reqwest::Client::new();
    let response = run_upstream(
        &client,
        &endpoint,
        "こんにちは。Hello world。",
        None,
        "auto",
        "en",
    )
    .await
    .unwrap();
    assert!(response.translated);
    assert!(response.content.contains("Hello."), "{}", response.content);
    assert!(
        response.content.contains("Hello world。"),
        "{}",
        response.content
    );
    let groups = seen.lock().unwrap().clone();
    assert_eq!(groups.len(), 2, "{groups:?}");
    assert_eq!(groups[0].0, "ja");
    assert_eq!(groups[1].0, "auto");
}

#[test]
fn cache_keys_include_source_and_format_and_skipped_results_are_not_cached() {
    let html = translate_cache_key("ja", "en", "html", "<p>hi</p>", None);
    let text = translate_cache_key("ja", "en", "text", "<p>hi</p>", None);
    let other_source = translate_cache_key("fr", "en", "html", "<p>hi</p>", None);
    assert_ne!(html, text);
    assert_ne!(html, other_source);

    let key = "translate-cache-skip-test-unique".to_owned();
    let skipped = TranslateResponse {
        content: "hi".to_owned(),
        spoiler: None,
        detected_language: Some("ja".to_owned()),
        provider: "libretranslate",
        translated: false,
    };
    cache_response(key.clone(), &skipped);
    assert!(cache_get(&key).is_none());

    let success = TranslateResponse {
        translated: true,
        ..skipped
    };
    cache_response(key.clone(), &success);
    let cached = cache_get(&key).expect("translated responses are cached");
    assert!(cached.translated);
}

#[test]
fn unclosed_html_tag_is_kept_as_literal_not_translatable_text() {
    let input = r#"<img src=x onerror="alert(1)" "#;
    assert_eq!(
        tokenize_pieces(input, true),
        vec![Piece::Literal {
            text: input.to_owned(),
            is_markup: true,
        }]
    );
    assert!(super::compile_fragment(input, true).segments.is_empty());
}
