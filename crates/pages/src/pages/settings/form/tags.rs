//! Local profile tags: the rules the instance applies, and the chip editor that edits them.
//!
//! Local tags live in `account.roles` as `badge: true` entries; a remote account's
//! badges come from its own server and cannot be edited here. The rules mirror the
//! backend's plain-text contract so a writer learns about a too-long or too-many tag before
//! a round trip: each value is split on commas, markup tags are stripped with entities
//! decoded and control characters removed as plain text, trimmed and deduplicated, then
//! capped at most 16 tags of at most 32 characters each. Saving an empty list clears every
//! tag.

use leptos::prelude::*;
use nodus_client_core::model::AccountRole;

/// The most local profile tags one account may carry.
pub const MAX_PROFILE_TAGS: usize = 16;

/// Characters one local profile tag may hold after cleaning and trimming.
pub const MAX_TAG_CHARS: usize = 32;

/// Whether `acct` names an account hosted by this instance.
///
/// A local account's `acct` has no `@host`; any account carrying a host is remote and
/// its badges are read-only here.
#[must_use]
pub fn is_local_account(acct: &str) -> bool {
    !acct.trim().contains('@')
}

/// The current local tag names an account carries.
///
/// Local tags are stored as badge roles; empty names are skipped, and the order the
/// instance published is preserved. Remote badge roles use the same shape, so this
/// also gives the read-only list shown for a remote account.
#[must_use]
pub fn tags_from_roles(roles: &[AccountRole]) -> Vec<String> {
    roles
        .iter()
        .filter(|role| role.badge)
        .map(|role| role.name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// One tag cleaned to the instance's plain-text rule.
///
/// Markup tags are stripped (with `script`/`style` bodies dropped), entities are decoded
/// once and control characters removed, matching the backend's `plain_text`. An empty
/// fragment is not an error; commas split tags on the wire, so an empty comma-separated
/// piece is ignored the same way the instance ignores it.
fn clean_tag(raw: &str) -> Result<Option<String>, String> {
    let tag = plain_text(raw);
    if tag.is_empty() {
        return Ok(None);
    }
    if tag.chars().count() > MAX_TAG_CHARS {
        return Err(format!("A tag may be at most {MAX_TAG_CHARS} characters."));
    }
    Ok(Some(tag))
}

/// Whether `<` at the start of a fragment opens markup rather than a bare angle bracket.
fn starts_markup(after_lt: &str) -> bool {
    let bytes = after_lt.as_bytes();
    match bytes.first() {
        Some(byte) if byte.is_ascii_alphabetic() || matches!(byte, b'!' | b'?') => true,
        Some(b'/') => bytes.get(1).is_some_and(u8::is_ascii_alphabetic),
        _ => false,
    }
}

/// The byte offset of a markup tag's closing `>` in the text after its `<`.
fn tag_end(after_lt: &str) -> Option<usize> {
    let mut quote = None;
    for (index, ch) in after_lt.char_indices() {
        if let Some(open) = quote {
            if ch == open {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '>' => return Some(index),
            _ => {}
        }
    }
    None
}

/// The text after the closing tag that ends the `name` element body, or nothing when the
/// opening tag is never closed.
fn skip_element_body<'a>(body: &'a str, name: &str) -> &'a str {
    let lower = body.to_ascii_lowercase();
    let needle = format!("</{}", name.to_ascii_lowercase());
    let mut offset = 0;
    while let Some(found) = lower[offset..].find(&needle) {
        let start = offset + found;
        let after = start + needle.len();
        let boundary = lower[after..].chars().next();
        if boundary.is_none_or(|ch| !ch.is_ascii_alphanumeric()) {
            let from = &body[after..];
            return tag_end(from).map_or("", |end| &from[end + 1..]);
        }
        offset = after;
    }
    ""
}

/// Removes comments, script/style bodies and markup tags, leaving bare angle brackets.
fn strip_markup(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(comment) = after.strip_prefix("!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        if !starts_markup(after) {
            out.push('<');
            rest = after;
            continue;
        }
        let Some(end) = tag_end(after) else {
            out.push('<');
            out.push_str(after);
            rest = "";
            break;
        };
        let tag = &after[..end];
        let body = &after[end + 1..];
        let trimmed = tag.trim_start();
        let closing = trimmed.starts_with('/');
        let name = trimmed
            .trim_start_matches('/')
            .trim_start()
            .split(|ch: char| ch.is_whitespace() || ch == '/')
            .next()
            .unwrap_or("");
        if !closing && (name.eq_ignore_ascii_case("script") || name.eq_ignore_ascii_case("style")) {
            rest = skip_element_body(body, name);
        } else {
            rest = body;
        }
    }
    out.push_str(rest);
    out
}

/// The plain text a reader sees for one tag value, mirroring the backend's `plain_text`.
fn plain_text(raw: &str) -> String {
    let stripped = strip_markup(raw);
    let decoded = nodus_ui::html::decode_html_entities(&stripped);
    decoded
        .chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Adds one input's comma-separated tags to the current list.
///
/// Duplicates are ignored (the instance deduplicates the same way), and a save that
/// would exceed the cap is refused before it is sent.
pub fn add_profile_tags(current: &[String], raw: &str) -> Result<Vec<String>, String> {
    let mut next = current.to_vec();
    for part in raw.split(',') {
        let Some(tag) = clean_tag(part)? else {
            continue;
        };
        if next.iter().any(|held| held == &tag) {
            continue;
        }
        if next.len() >= MAX_PROFILE_TAGS {
            return Err(format!(
                "An account may carry at most {MAX_PROFILE_TAGS} tags."
            ));
        }
        next.push(tag);
    }
    Ok(next)
}

/// Validates the whole list before it is sent; an empty list is a valid clear.
///
/// Each element is itself split on commas, matching what the instance does with every
/// value it receives, then cleaned, deduplicated and capped at 16 tags.
pub fn validate_profile_tags(tags: &[String]) -> Result<Vec<String>, String> {
    let mut clean = Vec::new();
    for raw in tags {
        for part in raw.split(',') {
            let Some(tag) = clean_tag(part)? else {
                continue;
            };
            if clean.iter().any(|held| held == &tag) {
                continue;
            }
            if clean.len() >= MAX_PROFILE_TAGS {
                return Err(format!(
                    "An account may carry at most {MAX_PROFILE_TAGS} tags."
                ));
            }
            clean.push(tag);
        }
    }
    Ok(clean)
}

/// The local tag chip editor, or the read-only explanation for a remote account.
///
/// The server paints the same tree with no callbacks and every control disabled, so
/// hydration finds the boxes already in place. A remote account never draws the input:
/// its badges are not this instance's tags to edit.
#[component]
pub fn ProfileTags(
    /// The tags currently on the account.
    #[prop(into)]
    tags: Signal<Vec<String>>,
    /// What the reader has typed into the new-tag field.
    #[prop(into)]
    draft: Signal<String>,
    /// Whether this account is hosted here and may edit tags.
    #[prop(into)]
    local: Signal<bool>,
    /// Whether a save is on its way.
    #[prop(into)]
    busy: Signal<bool>,
    /// The last save or validation report, when there was one.
    #[prop(into)]
    message: Signal<Option<String>>,
    /// Whether that report is a refusal, so it is announced as one.
    #[prop(into)]
    failed: Signal<bool>,
    /// Reports the new-tag field as it changes.
    #[prop(optional_no_strip)]
    on_draft: Option<Callback<String>>,
    /// Adds the comma-separated tags in the field.
    #[prop(optional_no_strip)]
    on_add: Option<Callback<String>>,
    /// Drops the tag at this position.
    #[prop(optional_no_strip)]
    on_remove: Option<Callback<usize>>,
    /// Saves the whole list, including an empty list that clears every tag.
    #[prop(optional_no_strip)]
    on_save: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        {move || {
            if local.get() {
                local_tags(tags, draft, busy, message, failed, on_draft, on_add, on_remove, on_save)
            } else {
                remote_tags(tags)
            }
        }}
    }
}

fn remote_tags(tags: Signal<Vec<String>>) -> AnyView {
    view! {
        <div class="flex min-w-0 flex-col gap-2" data-profile-tags="" data-tags-editable="false">
            <span class="label-text">"Tags"</span>
            <p class="text-xs opacity-60" data-profile-tags-remote="">
                "Profile tags can only be edited on local accounts. Badges on a remote account come from its own server."
            </p>
            {move || {
                let names = tags.get();
                (!names.is_empty())
                    .then(|| {
                        view! {
                            <ul class="flex min-w-0 flex-wrap gap-1" aria-label="Profile tags">
                                {names
                                    .into_iter()
                                    .map(|tag| {
                                        let tooltip = tag.clone();
                                        view! {
                                            <li
                                                class="badge badge-outline badge-sm max-w-full min-w-0 gap-1"
                                                title=tooltip
                                                data-profile-tag=""
                                                data-readonly-tag=""
                                            >
                                                <span class="min-w-0 truncate">{tag}</span>
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ul>
                        }
                    })
            }}
        </div>
    }
    .into_any()
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one chip editor tree: its signals, four verbs, chips, add form and save row"
)]
fn local_tags(
    tags: Signal<Vec<String>>,
    draft: Signal<String>,
    busy: Signal<bool>,
    message: Signal<Option<String>>,
    failed: Signal<bool>,
    on_draft: Option<Callback<String>>,
    on_add: Option<Callback<String>>,
    on_remove: Option<Callback<usize>>,
    on_save: Option<Callback<()>>,
) -> AnyView {
    let submit = move |event: leptos::ev::SubmitEvent| {
        stop_submit(&event);
        if let Some(on_add) = on_add {
            on_add.run(draft.get_untracked());
        }
    };
    view! {
        <div class="flex min-w-0 flex-col gap-2" data-profile-tags="" data-tags-editable="true">
            <span class="label-text">"Tags"</span>
            <span class="text-xs opacity-60">
                "Up to 16 tags, each at most 32 characters of plain text; markup is stripped. They appear beside your name; remove every tag to clear them."
            </span>
            <ul class="flex min-w-0 flex-wrap gap-1" aria-label="Profile tags">
                {move || {
                    tags.get()
                        .into_iter()
                        .enumerate()
                        .map(|(index, tag)| {
                            let label = format!("Remove tag {tag}");
                            let tooltip = tag.clone();
                            view! {
                                <li
                                    class="badge badge-outline badge-sm max-w-full min-w-0 gap-1"
                                    title=tooltip
                                    data-profile-tag=""
                                >
                                    <span class="min-w-0 truncate">{tag}</span>
                                    <button
                                        type="button"
                                        class="btn btn-ghost btn-xs shrink-0 px-1"
                                        aria-label=label
                                        title="Remove this tag"
                                        disabled=move || busy.get() || on_remove.is_none()
                                        on:click=move |_| {
                                            if let Some(on_remove) = on_remove {
                                                on_remove.run(index);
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
            <form class="flex items-end gap-2" on:submit=submit>
                <label class="form-control grow">
                    <span class="label-text">"Add a tag"</span>
                    <input
                        type="text"
                        class="input input-bordered input-sm w-full"
                        placeholder="A short label, comma-separated"
                        prop:value=move || draft.get()
                        disabled=move || busy.get() || on_draft.is_none()
                        on:input=move |event| {
                            if let Some(on_draft) = on_draft {
                                on_draft.run(event_target_value(&event));
                            }
                        }
                    />
                </label>
                <button
                    type="submit"
                    class="btn btn-outline btn-sm"
                    disabled=move || {
                        busy.get()
                            || on_add.is_none()
                            || draft.get().trim().is_empty()
                            || tags.get().len() >= MAX_PROFILE_TAGS
                    }
                >
                    "Add tag"
                </button>
            </form>
            <div class="flex items-center gap-3">
                <button
                    type="button"
                    class="btn btn-outline btn-sm"
                    disabled=move || busy.get() || on_save.is_none()
                    on:click=move |_| {
                        if let Some(on_save) = on_save {
                            on_save.run(());
                        }
                    }
                >
                    {move || if busy.get() { "Saving…" } else { "Save tags" }}
                </button>
                <span
                    class=move || {
                        if failed.get() {
                            "text-sm text-error"
                        } else {
                            "text-sm text-success"
                        }
                    }
                    role=move || if failed.get() { "alert" } else { "status" }
                >
                    {move || message.get().unwrap_or_default()}
                </span>
                <span class="ml-auto text-xs opacity-60 tabular-nums">
                    {move || format!("{} / {}", tags.get().len(), MAX_PROFILE_TAGS)}
                </span>
            </div>
        </div>
    }
    .into_any()
}

/// Keeps a submit from reloading the page, on the target that has a page to reload.
fn stop_submit(event: &leptos::ev::SubmitEvent) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    event.prevent_default();
}

#[cfg(test)]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _, Signal};
    use nodus_client_core::model::AccountRole;

    use super::{
        MAX_PROFILE_TAGS, MAX_TAG_CHARS, ProfileTags, ProfileTagsProps, add_profile_tags,
        is_local_account, tags_from_roles, validate_profile_tags,
    };

    fn role(name: &str, badge: bool) -> AccountRole {
        AccountRole {
            name: name.to_owned(),
            color: None,
            icon_url: None,
            icon_blurhash: None,
            description: String::new(),
            badge,
        }
    }

    fn render(tags: Vec<String>, local: bool) -> String {
        Owner::new().with(|| {
            ProfileTags(ProfileTagsProps {
                tags: Signal::stored(tags),
                draft: Signal::stored(String::new()),
                local: Signal::stored(local),
                busy: Signal::stored(false),
                message: Signal::stored(None),
                failed: Signal::stored(false),
                on_draft: None,
                on_add: None,
                on_remove: None,
                on_save: None,
            })
            .to_html()
        })
    }

    #[test]
    fn local_tags_are_badge_roles_and_local_accounts_have_no_host() {
        assert!(is_local_account("ada"));
        assert!(!is_local_account("ada@remote.example"));
        assert_eq!(
            tags_from_roles(&[
                role(" Rust ", true),
                role("Moderator", false),
                role("Art", true),
                role("", true),
            ]),
            vec!["Rust".to_owned(), "Art".to_owned()]
        );
    }

    #[test]
    fn markup_and_control_characters_are_stripped_as_plain_text() {
        assert_eq!(add_profile_tags(&[], "a<b>").unwrap(), vec!["a"]);
        assert_eq!(
            add_profile_tags(&[], " <b>Staff</b> & Friends\u{0}\t").unwrap(),
            vec!["Staff & Friends".to_owned()],
            "markup and control characters are stripped, matching the backend"
        );
        assert_eq!(
            add_profile_tags(&[], "<script>alert(1)</script>pixiv").unwrap(),
            vec!["pixiv"],
            "a script body is dropped, not left as text"
        );
        assert_eq!(
            add_profile_tags(&[], "1 < 2 and me <3 you").unwrap(),
            vec!["1 < 2 and me <3 you"],
            "a bare angle bracket is text"
        );
        assert_eq!(
            add_profile_tags(&[], "Cats &amp; dogs, Don&#39;t spoil").unwrap(),
            vec!["Cats & dogs", "Don't spoil"],
            "entities decode once"
        );
        assert_eq!(add_profile_tags(&[], "&amp;lt;").unwrap(), vec!["&lt;"]);
        assert_eq!(
            add_profile_tags(&[], "\u{7}").unwrap(),
            Vec::<String>::new(),
            "a tag with only control characters is dropped"
        );
    }

    #[test]
    fn a_tag_is_bounded_after_cleaning() {
        let long = "a".repeat(MAX_TAG_CHARS + 1);
        assert!(add_profile_tags(&[], &long).unwrap_err().contains("32"));
        let exact = "a".repeat(MAX_TAG_CHARS);
        assert_eq!(add_profile_tags(&[], &exact).unwrap(), vec![exact]);
        let wrapped = format!("<b>{}</b>", "a".repeat(MAX_TAG_CHARS));
        assert_eq!(
            add_profile_tags(&[], &wrapped)
                .unwrap()
                .first()
                .map(String::len),
            Some(MAX_TAG_CHARS),
            "stripped markup does not count toward the length cap"
        );
    }

    #[test]
    fn adding_and_validating_split_commas_deduplicate_and_cap_at_sixteen() {
        let tags = add_profile_tags(&[], " Rust, Art , Rust ").unwrap();
        assert_eq!(tags, vec!["Rust".to_owned(), "Art".to_owned()]);
        assert_eq!(
            validate_profile_tags(&["Rust, Art".to_owned(), " Rust ".to_owned()]).unwrap(),
            vec!["Rust".to_owned(), "Art".to_owned()]
        );
        let many: Vec<String> = (0..MAX_PROFILE_TAGS)
            .map(|index| format!("tag{index}"))
            .collect();
        assert!(
            add_profile_tags(&many, "one more")
                .unwrap_err()
                .contains("16")
        );
        let mut with_duplicate = many.clone();
        with_duplicate.push("tag0".to_owned());
        assert_eq!(validate_profile_tags(&with_duplicate).unwrap(), many);
        let mut overflow = many;
        overflow.push("one more".to_owned());
        assert!(validate_profile_tags(&overflow).unwrap_err().contains("16"));
        assert_eq!(validate_profile_tags(&[]).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn local_editor_paints_chips_input_and_secondary_save() {
        let html = render(vec!["Rust".to_owned(), "Art".to_owned()], true);
        assert!(html.contains("data-tags-editable=\"true\""), "{html}");
        assert!(html.contains(">Rust<"), "{html}");
        assert!(html.contains(">Art<"), "{html}");
        assert!(html.contains("aria-label=\"Remove tag Rust\""), "{html}");
        assert!(html.contains("Add a tag"), "{html}");
        assert!(html.contains("Save tags"), "{html}");
        assert!(html.contains("btn btn-outline btn-sm"), "{html}");
        assert!(html.contains("max-w-full min-w-0 gap-1"), "{html}");
        assert!(html.contains("min-w-0 truncate"), "{html}");
        assert!(
            !html.contains("btn-primary"),
            "Save tags stays secondary beside Save profile: {html}"
        );
        assert!(html.contains("disabled"), "{html}");
        assert!(html.contains("2 / 16"), "{html}");
    }

    #[test]
    fn remote_accounts_show_a_read_only_explanation_and_no_editor() {
        let html = render(vec!["18+".to_owned()], false);
        assert!(html.contains("data-tags-editable=\"false\""), "{html}");
        assert!(
            html.contains("can only be edited on local accounts"),
            "{html}"
        );
        assert!(html.contains("data-readonly-tag"), "{html}");
        assert!(html.contains("18+"), "{html}");
        assert!(html.contains("min-w-0 truncate"), "{html}");
        assert!(!html.contains("input"), "{html}");
        assert!(!html.contains("Save tags"), "{html}");
    }
}
