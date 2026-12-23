//! The reader's filters and featured tags: two lists, each with an add form.
//!
//! The card owns the list shape and the empty and error states; the caller supplies the
//! rows and the form, because both carry behaviour this crate cannot know.

use leptos::prelude::*;
use nodus_client_core::model::{Filter, FilterAction};

use crate::components::panel::Panel;

/// One filter, already reduced to what the row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterItem {
    pub id: String,
    pub title: String,
    pub detail: String,
}

/// What a filter does, in the word the row prints before its phrases.
///
/// Mastodon 4.4's `blur` is the stronger half of a warning — the post is there, behind a
/// click — and an action a newer instance invented is read as a warning too. Only `hide`
/// says "hides": telling the reader a post is dropped when the SDK would still show it
/// behind a warning would be a lie.
const fn action_detail(action: FilterAction) -> &'static str {
    match action {
        FilterAction::Hide => "hides",
        FilterAction::Warn | FilterAction::Blur | FilterAction::Unknown => "warns",
    }
}

/// Reduces one wire filter to the row the settings list paints.
///
/// Both paints build their rows here, so the list the server renders and the one the
/// browser hydrates name the same action in the same word.
#[must_use]
pub fn filter_item(filter: &Filter) -> FilterItem {
    let phrases = filter
        .keywords
        .iter()
        .map(|keyword| keyword.keyword.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    FilterItem {
        id: filter.id.clone(),
        title: filter.title.clone(),
        detail: format!("{}: {phrases}", action_detail(filter.filter_action)),
    }
}

/// The filter list, with the form that adds one below it.
#[component]
pub fn FiltersCard(
    #[prop(into)] filters: Signal<Vec<FilterItem>>,
    #[prop(into)] busy: Signal<bool>,
    #[prop(into)] error: Signal<Option<String>>,
    #[prop(optional_no_strip)] on_delete: Option<Callback<String>>,
    add_form: ChildrenFn,
) -> impl IntoView {
    view! {
        <Panel>
            <p class="text-sm opacity-70">
                "A filter hides a post, or shows it behind a warning. The instance applies it to timelines it returns."
            </p>

            <Show when=move || error.get().is_some()>
                <p class="text-sm text-error">{move || error.get().unwrap_or_default()}</p>
            </Show>

            <ul class="flex flex-col gap-2">
                {move || {
                    filters
                        .get()
                        .into_iter()
                        .map(|filter| {
                            let id = filter.id;
                            view! {
                                <li class="flex items-start justify-between gap-2 rounded-box bg-base-200 px-3 py-2">
                                    <div class="min-w-0">
                                        <p class="truncate text-sm font-medium">{filter.title}</p>
                                        <p class="truncate text-xs opacity-70">{filter.detail}</p>
                                    </div>
                                    <button
                                        class="btn btn-ghost btn-sm"
                                        disabled=on_delete.is_none()
                                        on:click=move |_| {
                                            if let Some(on_delete) = on_delete {
                                                on_delete.run(id.clone());
                                            }
                                        }
                                    >
                                        "Delete"
                                    </button>
                                </li>
                            }
                        })
                        .collect_view()
                }}
            </ul>

            <Show when=move || filters.get().is_empty() && !busy.get()>
                <p class="text-sm opacity-70">"No filters yet."</p>
            </Show>

            {add_form()}
        </Panel>
    }
}

/// One featured tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagItem {
    pub id: String,
    pub label: String,
}

/// The profile's tags, with the form that adds one below them.
#[component]
pub fn FeaturedTagsCard(
    #[prop(into)] tags: Signal<Vec<TagItem>>,
    #[prop(into)] busy: Signal<bool>,
    #[prop(into)] error: Signal<Option<String>>,
    #[prop(optional_no_strip)] on_delete: Option<Callback<String>>,
    add_form: ChildrenFn,
) -> impl IntoView {
    view! {
        <Panel>
            <p class="text-sm opacity-70">
                "Tags on your profile, so a visitor sees what you post about."
            </p>

            <Show when=move || tags.get().is_empty() fallback=|| ()>
                <p class="text-sm opacity-60">"No featured tags yet."</p>
            </Show>

            <ul class="flex flex-wrap gap-2">
                {move || {
                    tags
                        .get()
                        .into_iter()
                        .map(|tag| {
                            let id = tag.id;
                            view! {
                                <li class="badge badge-lg badge-outline gap-1">
                                    <span>{tag.label}</span>
                                    <button
                                        class="btn btn-ghost btn-sm"
                                        disabled=move || busy.get() || on_delete.is_none()
                                        on:click=move |_| {
                                            if let Some(on_delete) = on_delete {
                                                on_delete.run(id.clone());
                                            }
                                        }
                                    >
                                        "×"
                                    </button>
                                </li>
                            }
                        })
                        .collect_view()
                }}
            </ul>

            {add_form()}

            <Show when=move || error.get().is_some()>
                <p class="text-sm text-error">{move || error.get().unwrap_or_default()}</p>
            </Show>
        </Panel>
    }
}

#[cfg(test)]
mod tests {
    use nodus_client_core::model::{Filter, FilterAction, FilterKeyword};

    use super::{action_detail, filter_item};

    fn filter(action: FilterAction, keywords: &[&str]) -> Filter {
        Filter {
            id: "7".to_owned(),
            title: "Spoilers".to_owned(),
            context: Vec::new(),
            expires_at: None,
            filter_action: action,
            keywords: keywords
                .iter()
                .enumerate()
                .map(|(at, keyword)| FilterKeyword {
                    id: at.to_string(),
                    keyword: (*keyword).to_owned(),
                    whole_word: false,
                })
                .collect(),
        }
    }

    #[test]
    fn only_a_hide_filter_says_it_hides_the_post() {
        assert_eq!(action_detail(FilterAction::Hide), "hides");
        assert_eq!(action_detail(FilterAction::Warn), "warns");
    }

    #[test]
    fn mastodon_44_blur_and_an_unfamiliar_action_are_warnings() {
        // `blur` folds the post behind a click and an action this client cannot name is
        // read the same way, so neither may claim the post was dropped.
        assert_eq!(action_detail(FilterAction::Blur), "warns");
        assert_eq!(action_detail(FilterAction::Unknown), "warns");
    }

    #[test]
    fn a_row_names_its_action_then_its_phrases() {
        let row = filter_item(&filter(FilterAction::Blur, &["spoiler", "leak"]));
        assert_eq!(row.id, "7");
        assert_eq!(row.title, "Spoilers");
        assert_eq!(row.detail, "warns: spoiler, leak");
    }

    #[test]
    fn a_hidden_filter_keeps_its_phrases_after_the_hides_word() {
        let row = filter_item(&filter(FilterAction::Hide, &["spoiler"]));
        assert_eq!(row.detail, "hides: spoiler");
    }
}
