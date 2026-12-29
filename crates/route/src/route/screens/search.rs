//! Search across accounts, posts and hashtags.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Status;
use nodus_state::page::{PageItems, PageKind};

use crate::components::CardRenderer;
use crate::pages::search::SearchPage;
use crate::relative_age;

use super::super::Runtime;

#[component]
pub fn SearchScreen(runtime: Arc<dyn Runtime>, card: CardRenderer) -> impl IntoView {
    let revision = runtime.revision();
    let seed = runtime.query("q").unwrap_or_default();
    let cached = (!seed.trim().is_empty())
        .then(|| runtime.page(&search(&seed)))
        .flatten();
    let cached_empty = match &cached {
        Some(entry) => match &entry.items {
            PageItems::Search(r) => {
                r.accounts.is_empty() && r.statuses.is_empty() && r.hashtags.is_empty()
            }
            _ => false,
        },
        None => false,
    };
    let should_ask = !seed.trim().is_empty()
        && (cached.is_none() || (query_looks_resolvable(&seed) && cached_empty));
    let asked = RwSignal::new(if cached.is_none() {
        String::new()
    } else {
        seed.clone()
    });
    let query = RwSignal::new(seed.clone());
    let loading = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let alive = crate::Alive::new();

    let found = Signal::derive({
        let runtime = Arc::clone(&runtime);
        move || {
            revision.get();
            let text = asked.get();
            if text.trim().is_empty() {
                return None;
            }
            match runtime.page(&search(&text))?.items {
                PageItems::Search(results) => Some(*results),
                _ => None,
            }
        }
    });
    let accounts = Signal::derive(move || found.get().map_or_default(|found| found.accounts));
    let statuses = Signal::derive(move || found.get().map_or_default(|found| found.statuses));
    let tags = Signal::derive(move || found.get().map_or_default(|found| found.hashtags));
    let searched = Signal::derive(move || !asked.get().trim().is_empty());

    let ask: Callback<()> = Callback::new({
        let runtime = Arc::clone(&runtime);
        move |()| {
            let text = query.get_untracked().trim().to_owned();
            if text.is_empty() {
                return;
            }
            loading.set(true);
            error.set(None);
            let asked_text = text.clone();
            let done = Callback::new(move |result: Result<(), String>| {
                alive.if_alive(|| {
                    loading.set(false);
                    match result {
                        Ok(()) => asked.set(asked_text.clone()),
                        Err(message) => error.set(Some(message)),
                    }
                });
            });
            runtime.load_page(search(&text), None, done);
        }
    });

    if should_ask {
        ask.run(());
    }

    let on_query = Callback::new(move |text: String| query.set(text));
    let age_of = Callback::new({
        let runtime = Arc::clone(&runtime);
        move |created: String| relative_age(&created, runtime.now_millis())
    });
    let card = Callback::new(move |status: Status| {
        card(status, nodus_ui::media_grid::GalleryMode::Compact)
    });

    view! {
        <SearchPage
            query=query.into()
            accounts=accounts
            statuses=statuses
            tags=tags
            searched=searched
            loading=loading.into()
            error=error.into()
            on_query=on_query
            on_search=ask
            age_of=Some(age_of)
            card=Some(card)
        />
    }
}

fn search(query: &str) -> PageKind {
    PageKind::Search(query.to_owned())
}

fn query_looks_resolvable(query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.contains("://") {
        return true;
    }
    let rest = match trimmed.get(..5) {
        Some(prefix) if prefix.eq_ignore_ascii_case("acct:") => &trimmed[5..],
        _ => trimmed,
    };
    let rest = rest.trim_start_matches('@');
    let Some((user, host)) = rest.split_once('@') else {
        return false;
    };
    !user.is_empty()
        && !host.is_empty()
        && host.contains('.')
        && !host.contains('@')
        && !user.contains(char::is_whitespace)
        && !host.contains(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use leptos::prelude::{Callback, IntoAny as _, Owner, RenderHtml as _, Signal};
    use nodus_client_core::model::{SearchResults, Status, Tag};
    use nodus_state::page::{PageEntry, PageItems, PageKind};

    use super::{SearchScreen, SearchScreenProps};
    use crate::components::CardRenderer;
    use crate::route::{Runtime, TimelineKind, TimelineReply};

    struct PrefetchedSearchRuntime;

    impl Runtime for PrefetchedSearchRuntime {
        fn revision(&self) -> Signal<u64> {
            Signal::derive(|| 0)
        }

        fn now_millis(&self) -> f64 {
            0.0
        }

        fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
            TimelineReply::unavailable()
        }

        fn load_timeline(
            &self,
            _kind: TimelineKind,
            _cursor: Option<String>,
            _done: Callback<Result<(), String>>,
        ) {
        }

        fn page(&self, kind: &PageKind) -> Option<PageEntry> {
            match kind {
                PageKind::Search(q) if q == "#rust" => Some(PageEntry {
                    items: PageItems::Search(Box::new(SearchResults {
                        accounts: Vec::new(),
                        statuses: Vec::new(),
                        hashtags: vec![Tag {
                            id: None,
                            name: "rust".to_owned(),
                            url: "https://example.org/tags/rust".to_owned(),
                            history: Vec::new(),
                            following: false,
                            statuses_count: None,
                            following_count: None,
                        }],
                    })),
                    cursor: None,
                    fetched_at: None,
                }),
                _ => None,
            }
        }

        fn query(&self, key: &str) -> Option<String> {
            (key == "q").then(|| "#rust".to_owned())
        }
    }

    #[test]
    fn prefetched_search_does_not_fail_on_ssr() {
        let card: CardRenderer =
            Arc::new(|_status: Status, _gallery: nodus_ui::media_grid::GalleryMode| ().into_any());
        let html = Owner::new().with(|| {
            SearchScreen(SearchScreenProps {
                runtime: Arc::new(PrefetchedSearchRuntime),
                card,
            })
            .to_html()
        });
        assert!(html.contains("#rust"), "{html}");
        assert!(
            !html.contains("This page is not available without the app."),
            "{html}"
        );
    }
}
