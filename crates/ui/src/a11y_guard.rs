//! Source-level guards for the accessible-name rules the audit could not test.
//!
//! `docs/15-hig-conformance.md` rows C1, U2 and B1: a placeholder is not a name once
//! text is entered, an icon-only control has nothing else to announce, and a content-area
//! button is read as either a glyph or a word but not both. All three are properties of
//! painted markup, so these tests read the sources the way `typography_guard.rs` does. A
//! field passes when it carries `aria-label`/`aria-labelledby`, is wrapped in a `<label>`,
//! or names an `id` that a `<label for=…>` points at. An icon-only button or link passes
//! only with an ARIA name: `title` alone is not enough, because it never appears on touch.
//!
//! B1 exempts header bars. The rail and the mobile bottom bar are the same exception in a
//! different place: a destination row is a glyph with its word, and the two are read as
//! one signpost rather than as a button with a decorative icon.

use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn every_input_has_an_accessible_name() {
    let violations = scan(|file, source| {
        let lines: Vec<&str> = source.lines().collect();
        let mut found = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            if !is_input(line) {
                continue;
            }
            let block = element_block(&lines, index, "</input>");
            if has_aria_name(&block) {
                continue;
            }
            if let Some(id) = attribute(&block, "id")
                && source.lines().any(|other| {
                    other.contains("<label")
                        && attribute(other, "for").is_some_and(|target| target == id)
                })
            {
                continue;
            }
            if wrapped_in_label(&lines, index) {
                continue;
            }
            found.push((index + 1, line.trim().to_owned()));
        }
        format_findings(file, &found)
    });
    assert_clean("inputs without an accessible name", &violations);
}

#[test]
fn every_icon_only_control_has_an_accessible_name() {
    let violations = scan(|file, source| {
        let lines: Vec<&str> = source.lines().collect();
        let mut found = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let close = if is_button(line) {
                "</button>"
            } else if is_link(line) {
                "</a>"
            } else {
                continue;
            };
            let block = element_block(&lines, index, close);
            if !block.contains("<Icon") {
                continue;
            }
            // Any visible literal is a label; only an element whose whole content is an
            // icon (plus bindings) has no name of its own.
            if visible_words(&block).is_empty() && !has_aria_name(&block) {
                found.push((index + 1, line.trim().to_owned()));
            }
        }
        format_findings(file, &found)
    });
    assert_clean("icon-only controls without an ARIA name", &violations);
}

/// Row B1: outside a header bar a button has an icon or a label, not both. The scan is
/// mechanical because the two halves are visible in the source: an `<Icon>`/`<svg>` child
/// is the glyph, and a quoted literal outside a tag is the label. A numeric binding is a
/// count, not a label, so the status action row (`verb`) keeps its glyph.
#[test]
fn content_buttons_do_not_pair_an_icon_with_a_label() {
    let violations = scan(|file, source| {
        if b1_exempt(file) {
            return None;
        }
        let lines: Vec<&str> = source.lines().collect();
        let mut found = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            if !is_button(line) {
                continue;
            }
            let block = element_block(&lines, index, "</button>");
            let has_icon = block.contains("<Icon") || block.contains("<svg");
            if has_icon && has_visible_label(&block) {
                found.push((index + 1, line.trim().to_owned()));
            }
        }
        format_findings(file, &found)
    });
    assert_clean(
        "content buttons that pair an icon with a label",
        &violations,
    );
}

/// The controls B1 does not reach. The reason is carried beside each path so a future
/// reader can tell an exemption from an oversight.
const B1_EXEMPT: &[(&str, &str)] = &[
    (
        "crates/ui/src/components/frame/mod.rs",
        "the mobile sticky header bar, which B1 exempts by name",
    ),
    (
        "crates/ui/src/components/rail/mod.rs",
        "the rail's navigation rows, where the glyph and the label are one signpost",
    ),
    (
        "crates/ui/src/components/shell/mod.rs",
        "the mobile bottom bar's destination cells, the rail's counterpart",
    ),
];

fn b1_exempt(file: &Path) -> bool {
    B1_EXEMPT.iter().any(|(path, _)| file.ends_with(path))
}

/// True when the element's content, not its attributes, contains a quoted literal with a
/// word in it. `visible_words` resets its tag state per line, which is enough for the
/// single-line elements it was written for but reads a multi-line `aria-label` as text.
fn has_visible_label(block: &str) -> bool {
    let markup = block
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut in_tag = false;
    let mut in_string = false;
    let mut current = String::new();
    for c in markup.chars() {
        match c {
            '<' if !in_string => in_tag = true,
            '>' if !in_string => in_tag = false,
            '"' if !in_tag => {
                in_string = !in_string;
                if !in_string && current.chars().any(char::is_alphanumeric) {
                    return true;
                }
                current.clear();
            }
            c if !in_tag && in_string => current.push(c),
            _ => {}
        }
    }
    false
}

/// Row S4 had "None" as its guard. The absence of the branch was the finding, so the
/// assertion is that the branch exists and actually strengthens the shared tokens rather
/// than naming a second palette.
#[test]
fn the_theme_has_high_contrast_and_forced_colours_branches() {
    let theme = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web-shared/style/theme.css");
    let css = fs::read_to_string(&theme).expect("theme.css is part of the workspace");
    let contrast = css
        .split("@media (prefers-contrast: more)")
        .nth(1)
        .expect("a prefers-contrast branch (HIG S4)");
    // Both themes must be strengthened: checking only the branch as a whole would pass
    // while one theme kept its low-contrast border.
    let (light, dark) = contrast
        .split_once("[data-theme=\"dark\"]")
        .expect("the high-contrast branch covers the dark theme too");
    for (theme, body) in [("light", light), ("dark", dark)] {
        for token in ["--color-base-content", "--color-base-300"] {
            assert!(
                body.contains(token),
                "the high-contrast {theme} branch must strengthen {token}, not invent a palette"
            );
        }
    }
    assert!(
        css.contains("@media (forced-colors: active)"),
        "a forced-colors branch keeps custom paint from fighting the system (HIG S4)"
    );
}

/// A status card's `contain: layout style` creates a stacking context, so an open reaction or
/// emoji dropdown inside a card would paint under the next card. The shared theme raises
/// the card with the open disclosure, below the sticky header (`z-30`) and modals (`z-50`).
#[test]
fn an_open_details_raises_its_card_between_cards_and_chrome() {
    let theme = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web-shared/style/theme.css");
    let css = fs::read_to_string(&theme).expect("theme.css is part of the workspace");
    let rule = css
        .split_once(".card:has(details[open]) {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(rule, _)| rule)
        .expect("an open-card stacking rule for details dropdowns");
    let z = rule
        .split_once("z-index:")
        .and_then(|(_, rest)| rest.split(';').next())
        .and_then(|value| value.trim().parse::<u32>().ok())
        .expect("the open-card rule must set a numeric z-index");
    assert!(z > 0, "the open card must rise above its siblings: {rule}");
    assert!(
        z < 30,
        "the open card must stay below the sticky header (z-30) and modals (z-50): {rule}"
    );
}

/// Status bodies are sanitized remote HTML: their links carry no classes we chose, so the
/// shared body class is the only scope that can restyle them without reaching UI anchors.
#[test]
fn status_body_links_are_styled_by_the_shared_theme() {
    let theme = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web-shared/style/theme.css");
    let css = fs::read_to_string(&theme).expect("theme.css is part of the workspace");
    let rule = css
        .split_once(".nodus-status-body a {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(rule, _)| rule)
        .expect("a scoped link rule for status bodies");
    for property in [
        "color: var(--color-primary)",
        "cursor: pointer",
        "text-decoration: underline",
        "text-underline-offset",
    ] {
        assert!(
            rule.contains(property),
            "status links must declare {property}, got: {rule}"
        );
    }
}

/// The sanitised body marks mentions and hashtags so they read as people and topics
/// rather than as ordinary outbound links; the styles stay under the body wrapper so
/// UI anchors and rail links are untouched.
#[test]
fn status_body_mentions_and_hashtags_are_styled_distinctly() {
    let theme = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web-shared/style/theme.css");
    let css = fs::read_to_string(&theme).expect("theme.css is part of the workspace");
    let role_rule = css
        .split_once(".nodus-status-body a.mention,")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(rule, _)| rule)
        .expect("a shared scoped rule for mention and hashtag links");
    for property in [
        "color: var(--color-primary)",
        "cursor: pointer",
        "font-weight: 600",
        "text-decoration: underline",
        "text-underline-offset",
    ] {
        assert!(
            role_rule.contains(property),
            "mention/hashtag links must declare {property}, got: {role_rule}"
        );
    }
    let mention_rule = css
        .split_once(".nodus-status-body a.mention {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(rule, _)| rule)
        .expect("a distinct mention rule");
    assert!(
        mention_rule.contains("text-decoration-style: dotted"),
        "mentions need a different underline from ordinary links: {mention_rule}"
    );
    let hashtag_rule = css
        .rsplit_once(".nodus-status-body a.hashtag {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(rule, _)| rule)
        .expect("a distinct hashtag rule");
    assert!(
        hashtag_rule.contains("background-color: color-mix("),
        "hashtags need a subtle pill so they read as topics: {hashtag_rule}"
    );
    assert!(
        css.contains(".nodus-status-body a.mention:focus-visible"),
        "mention and hashtag links need a visible focus state"
    );
    assert!(
        css.contains(".nodus-status-body a.mention:hover"),
        "mention and hashtag links need a hover state"
    );
}

fn assert_clean(rule: &str, violations: &[String]) {
    assert!(
        violations.is_empty(),
        "{rule}: {} source line(s) break the rule\n{}",
        violations.len(),
        violations.join("\n")
    );
}

fn is_input(line: &str) -> bool {
    !is_comment(line) && line.contains("<input") && !line.contains("</input>")
}

fn is_button(line: &str) -> bool {
    !is_comment(line) && line.contains("<button") && !line.contains("</button>")
}

fn is_link(line: &str) -> bool {
    !is_comment(line) && line.contains("<a ") && !line.contains("</a>")
}

fn is_comment(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*")
}

/// The element's own markup, from its opening line to the closing tag (or a self-closing
/// `/>`). A `leptos::view!` element is never nested with the same tag in this codebase.
fn element_block(lines: &[&str], start: usize, close: &str) -> String {
    let mut block = String::new();
    for line in lines.iter().skip(start).take(80) {
        block.push_str(line);
        block.push('\n');
        if line.contains(close) || (block.contains("<input") && line.contains("/>")) {
            break;
        }
    }
    block
}

fn has_aria_name(block: &str) -> bool {
    block.contains("aria-label") || block.contains("aria-labelledby")
}

/// The value of `name=…` in one element, as written in the source (quoted string, binding
/// or `format!` call). Compared textually so a dynamic `id`/`for` pair still matches.
fn attribute<'a>(block: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=");
    let start = block.find(&needle)? + needle.len();
    let rest = &block[start..];
    let end = rest.find([' ', '\n', '>']).unwrap_or(rest.len());
    Some(rest[..end].trim().trim_matches('"'))
}

/// True when the nearest markup before the input is an unclosed `<label>`.
fn wrapped_in_label(lines: &[&str], index: usize) -> bool {
    for line in lines[..index].iter().rev().take(15) {
        if line.contains("<label") && !line.contains("</label>") {
            return true;
        }
        if line.contains("<input") || line.contains("</label>") {
            return false;
        }
    }
    false
}

/// Lowercase words that are not part of a tag, an attribute or a comment. A quoted string
/// in the view is visible text; the names of bindings are not.
fn visible_words(block: &str) -> Vec<String> {
    let mut words = Vec::new();
    for line in block.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") {
            continue;
        }
        let mut in_tag = false;
        let mut in_string = false;
        let mut current = String::new();
        for c in line.chars() {
            match c {
                '<' if !in_string => in_tag = true,
                '>' if !in_string => in_tag = false,
                '"' if !in_tag => {
                    in_string = !in_string;
                    if !in_string && !current.trim().is_empty() {
                        words.push(current.trim().to_owned());
                    }
                    current.clear();
                }
                c if !in_tag && in_string => current.push(c),
                _ => {}
            }
        }
    }
    words
}

fn format_findings(file: &Path, found: &[(usize, String)]) -> Option<String> {
    if found.is_empty() {
        return None;
    }
    Some(
        found
            .iter()
            .map(|(line, text)| format!("{}:{line}: {text}", file.display()))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn scan(check: impl Fn(&Path, &str) -> Option<String>) -> Vec<String> {
    let web = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/ui is two levels below the workspace")
        .parent()
        .expect("crates/ui is two levels below the workspace");
    let mut files = Vec::new();
    walk(&web.join("crates"), &mut files);

    let mut violations = Vec::new();
    for file in files {
        let Ok(source) = fs::read_to_string(&file) else {
            continue;
        };
        if let Some(report) = check(&file, &source) {
            violations.push(report);
        }
    }
    violations
}

fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            walk(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            // This file quotes the patterns it bans.
            if path.file_name().is_some_and(|name| name == "a11y_guard.rs") {
                continue;
            }
            files.push(path);
        }
    }
}
