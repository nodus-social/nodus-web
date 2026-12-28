//! Translating one status: what the body shows and the request both paths send.
//!
//! The body owns the signals; this module owns the decisions around them — when a post can
//! be translated, when the automatic switch should send its one request, and how the answer
//! is folded back into the card.

use leptos::prelude::*;

/// A translated body and warning, kept together because the warning is part of the post.
#[derive(Clone, Debug)]
pub(super) struct Translation {
    pub(super) content: String,
    pub(super) spoiler: Option<String>,
}

#[derive(serde::Serialize)]
struct TranslateRequest {
    text: String,
    spoiler: Option<String>,
    source: Option<String>,
    target: String,
}

#[cfg(target_arch = "wasm32")]
#[derive(serde::Deserialize)]
struct TranslateResponse {
    content: String,
    spoiler: Option<String>,
}

#[cfg(target_arch = "wasm32")]
#[derive(serde::Deserialize)]
struct TranslateError {
    error: String,
}

/// Where one card is on the way to a translation.
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TranslationProgress {
    /// Nothing requested and nothing shown.
    Idle,
    /// A request is in flight.
    InFlight,
    /// A translation is on screen.
    Shown,
}

/// Whether a status has text worth translating and names a different language from the
/// reader's.
pub(super) fn can_translate(source: Option<&str>, target: &str, has_text: bool) -> bool {
    if !has_text {
        return false;
    }
    match source.map(str::trim).filter(|s| !s.is_empty()) {
        Some(source) => !same_language(source, target),
        // Many remote posts (e.g. Misskey) omit a language tag; offer Translate and let
        // the translation service auto-detect the source language.
        None => true,
    }
}

/// Whether two codes name the same language. `en-US` and `en` do, and a reader who set
/// `pt-BR` should not be offered a translation of every `pt` post.
pub(super) fn same_language(left: &str, right: &str) -> bool {
    primary(left) == primary(right)
}

fn primary(code: &str) -> String {
    code.trim()
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Whether the automatic path should send its one request for this card now.
///
/// `offered` is the reader's switch combined with this post's languages; `progress` keeps
/// an in-flight request and a translation already on screen from starting another one, and
/// `attempted` keeps a rerun of the effect from retrying the same post.
#[cfg(any(target_arch = "wasm32", test))]
pub(super) fn auto_wanted(
    offered: bool,
    dismissed: bool,
    progress: TranslationProgress,
    attempted: bool,
) -> bool {
    offered && !dismissed && progress == TranslationProgress::Idle && !attempted
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static CLIENT_CACHE: std::cell::RefCell<std::collections::HashMap<String, Translation>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

#[cfg(target_arch = "wasm32")]
fn client_cache_key(target: &str, text: &str, spoiler: Option<&str>) -> String {
    format!("{target}\0{text}\0{}", spoiler.unwrap_or_default())
}

#[cfg(target_arch = "wasm32")]
pub(super) fn cached_translation(
    target: &str,
    text: &str,
    spoiler: Option<&str>,
) -> Option<Translation> {
    let key = client_cache_key(target, text, spoiler);
    CLIENT_CACHE.with(|cache| cache.borrow().get(&key).cloned())
}

#[cfg(target_arch = "wasm32")]
fn store_cached_translation(target: &str, text: &str, spoiler: Option<&str>, value: Translation) {
    let key = client_cache_key(target, text, spoiler);
    CLIENT_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if map.len() >= 500 {
            map.clear();
        }
        map.insert(key, value);
    });
}

/// Sends one translation request and folds the answer into the card's signals.
///
/// Both the button and the automatic path call this; callers guard against duplicate
/// requests, so this performs exactly the request they decided on. The answer lands after
/// an await, when the card may already have unmounted and disposed its signals, so every
/// write past the await is a `try_set`: a disposed card drops the answer instead of
/// panicking inside the wasm executor.
pub(super) fn request(
    target: String,
    text: String,
    spoiler: Option<String>,
    source: Option<String>,
    set_translated: WriteSignal<Option<Translation>>,
    set_translating: WriteSignal<bool>,
    set_error: WriteSignal<Option<String>>,
) {
    let request = TranslateRequest {
        text,
        spoiler,
        source,
        target,
    };
    set_translating.set(true);
    set_error.set(None);
    #[cfg(target_arch = "wasm32")]
    {
        use gloo_net::http::Request;
        if let Some(hit) =
            cached_translation(&request.target, &request.text, request.spoiler.as_deref())
        {
            set_translated.try_set(Some(hit));
            set_translating.try_set(false);
            return;
        }
        leptos::task::spawn_local(async move {
            let cache_target = request.target.clone();
            let cache_text = request.text.clone();
            let cache_spoiler = request.spoiler.clone();
            let response = match Request::post("/public-api/translate")
                .json(&request)
                .map_err(|error| error.to_string())
            {
                Ok(request) => request.send().await.map_err(|error| error.to_string()),
                Err(error) => Err(error),
            };
            let result = match response {
                Ok(response) if response.ok() => response
                    .json::<TranslateResponse>()
                    .await
                    .map_err(|error| error.to_string()),
                Ok(response) => match response.json::<TranslateError>().await {
                    Ok(error) => Err(error.error),
                    Err(_) => Err(format!(
                        "The translation service answered {}.",
                        response.status()
                    )),
                },
                Err(error) => Err(format!("Could not reach the translator: {error}")),
            };
            match result {
                Ok(translation) => {
                    let value = Translation {
                        content: translation.content,
                        spoiler: translation.spoiler,
                    };
                    store_cached_translation(
                        &cache_target,
                        &cache_text,
                        cache_spoiler.as_deref(),
                        value.clone(),
                    );
                    set_translated.try_set(Some(value));
                }
                Err(error) => {
                    set_error.try_set(Some(error));
                }
            }
            set_translating.try_set(false);
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (request, set_translated);
        set_translating.set(false);
    }
}

/// A profile description with a `Translate` / `Show original` toggle.
#[component]
pub fn TranslatableBio(
    raw: String,
    emojis: Vec<nodus_client_core::model::CustomEmoji>,
) -> impl IntoView {
    let links = crate::links::hosts();
    let (translated, set_translated) = signal(None::<Translation>);
    let (translating, set_translating) = signal(false);
    let (error, set_error) = signal(None::<String>);

    let original_raw = StoredValue::new(raw.clone());
    let html = StoredValue::new(move || {
        if let Some(t) = translated.get() {
            crate::html::prepared_with_hosts(&t.content, &emojis, &links)
        } else {
            crate::html::prepared_with_hosts(&raw, &emojis, &links)
        }
    });

    let start = Callback::new(move |()| {
        if translated.get_untracked().is_some() {
            set_translated.set(None);
            set_error.set(None);
            return;
        }
        if translating.get_untracked() {
            return;
        }
        let target = crate::translation::target_language().unwrap_or_else(|| "en".to_owned());
        request(
            target,
            original_raw.get_value(),
            None,
            None,
            set_translated,
            set_translating,
            set_error,
        );
    });

    #[cfg(target_arch = "wasm32")]
    {
        let attempted = StoredValue::new(false);
        let start_auto = start;
        Effect::new(move |_| {
            if crate::translation::auto_enabled()
                && !attempted.get_value()
                && !translating.get_untracked()
                && translated.get_untracked().is_none()
            {
                attempted.set_value(true);
                start_auto.run(());
            }
        });
    }

    let can = Signal::derive(|| true);
    view! {
        <div class="flex flex-col gap-1">
            <div
                class="nodus-status-body whitespace-pre-line text-sm leading-relaxed"
                inner_html=move || html.with_value(|f| f())
            ></div>
            {control(can, translating, translated, error, start)}
        </div>
    }
}

/// The one control that asks for a translation, drawn in both branches of a post.
pub(super) fn control(
    can_translate: Signal<bool>,
    translating: ReadSignal<bool>,
    translated: ReadSignal<Option<Translation>>,
    error: ReadSignal<Option<String>>,
    start: Callback<()>,
) -> AnyView {
    view! {
        <Show when=move || can_translate.get()>
            <div class="flex flex-col gap-1">
                <button
                    type="button"
                    class="btn btn-ghost btn-sm"
                    disabled=move || translating.get()
                    on:click=move |_| start.run(())
                >
                    // The label is the card's translation state and it changes once the
                    // request is under way: a live region that exists from the first paint
                    // is what lets a screen reader announce `Translating…` when it replaces
                    // `Translate`. Not a role on the button itself, which has to stay a
                    // button.
                    <span role="status">
                        {move || match (translating.get(), translated.get().is_some()) {
                            (true, _) => "Translating…".to_owned(),
                            (false, true) => "Show original".to_owned(),
                            (false, false) => "Translate".to_owned(),
                        }}
                    </span>
                </button>
                <Show when=move || error.get().is_some()>
                    <span class="text-xs text-error" role="alert">
                        {move || error.get().unwrap_or_default()}
                    </span>
                </Show>
            </div>
        </Show>
    }
    .into_any()
}
