//! Source-level guards for the GNOME HIG typography and writing rules.
//!
//! The audit (`docs/15-hig-conformance.md`, §4) recorded "No spec" for the
//! all-caps labels and "no unit test asserts sizes" for the hard-coded font
//! sizes: both rules live in painted markup, which a unit test cannot read
//! without a browser. These tests read the sources instead, so a class string
//! that reintroduces an all-caps label, an arbitrary pixel font size or a
//! trailing period on a label fails before it reaches a screenshot baseline.

use std::fs;
use std::path::{Path, PathBuf};

/// A source line the guards must not flag. Keep this list short: every entry is
/// a rule the HIG does allow, not a rule that was inconvenient.
const ALLOWED: &[Allow] = &[
    // No entry yet. After the §4 fix there is no label that legitimately needs
    // all-caps, an arbitrary pixel size, or a trailing period. Add one only
    // with a reason that quotes the HIG rule the line satisfies.
];

struct Allow {
    /// Suffix of the file path, using `/` separators.
    file: &'static str,
    /// Text that must appear on the line for the entry to apply.
    needle: &'static str,
    /// Why the line is allowed.
    why: &'static str,
}

#[test]
fn no_all_caps_micro_labels() {
    let violations = scan(|path, line| {
        if is_comment(line) {
            return None;
        }
        let has_token = line
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| word == "uppercase");
        has_token.then(|| "`uppercase` class (HIG: do not capitalize every letter)".to_owned())
    });
    assert_clean("all-caps labels", &violations);
}

#[test]
fn no_hard_coded_pixel_font_sizes() {
    let violations = scan(|path, line| {
        if is_comment(line) {
            return None;
        }
        has_px_font_size(line)
            .then(|| "`text-[Npx]` size (HIG: express font sizes as relative values)".to_owned())
    });
    assert_clean("hard-coded font sizes", &violations);
}

#[test]
fn labels_do_not_end_with_a_period() {
    let violations = scan(|path, line| {
        if is_comment(line) || !is_label_line(line) {
            return None;
        }
        let ends_with_period = string_literals(line)
            .iter()
            .any(|literal| literal.ends_with('.') && !literal.ends_with("…"));
        ends_with_period
            .then(|| "label ends with a period (HIG: text generally does not)".to_owned())
    });
    assert_clean("trailing periods on labels", &violations);
}

fn assert_clean(rule: &str, violations: &[String]) {
    assert!(
        violations.is_empty(),
        "{rule}: {} source line(s) break the rule\n{}",
        violations.len(),
        violations.join("\n")
    );
}

/// Run `check` over every `.rs` file in the workspace's `crates` directory.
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
        let shown = file
            .strip_prefix(web)
            .unwrap_or(&file)
            .display()
            .to_string();
        for (index, line) in source.lines().enumerate() {
            if is_allowed(&shown, line) {
                continue;
            }
            if let Some(why) = check(&file, line) {
                violations.push(format!("{shown}:{}: {why}: {}", index + 1, line.trim()));
            }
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
            // This file quotes every pattern it bans.
            if path
                .file_name()
                .is_some_and(|name| name == "typography_guard.rs")
            {
                continue;
            }
            files.push(path);
        }
    }
}

fn is_allowed(file: &str, line: &str) -> bool {
    ALLOWED.iter().any(|allow| {
        if !file.ends_with(allow.file) || !line.contains(allow.needle) {
            return false;
        }
        let _ = allow.why;
        true
    })
}

fn is_comment(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*")
}

/// A line that paints a label: an attribute, a heading, a button or a summary.
fn is_label_line(line: &str) -> bool {
    [
        "aria-label=",
        "<h1",
        "<h2",
        "<h3",
        "<button",
        "<summary",
        "btn",
    ]
    .iter()
    .any(|marker| line.contains(marker))
}

/// The contents of the double-quoted literals on one line, escapes resolved
/// only far enough to compare the final character.
fn string_literals(line: &str) -> Vec<String> {
    let mut literals = Vec::new();
    let mut chars = line.char_indices().peekable();
    while let Some((start, _)) = chars.next() {
        if line.as_bytes().get(start).copied() != Some(b'"') {
            continue;
        }
        let mut literal = String::new();
        let mut escaped = false;
        for (_, c) in chars.by_ref() {
            if escaped {
                literal.push('\\');
                literal.push(c);
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                break;
            } else {
                literal.push(c);
            }
        }
        literals.push(literal);
    }
    literals
}

/// True for `text-[10px]` and `text-[0.6rem]`-style arbitrary sizes.
fn has_px_font_size(line: &str) -> bool {
    let mut rest = line;
    while let Some(index) = rest.find("text-[") {
        rest = &rest[index + "text-[".len()..];
        let Some(end) = rest.find(']') else {
            return false;
        };
        let value = &rest[..end];
        if let Some(number) = value.strip_suffix("px") {
            if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit() || c == '.') {
                return true;
            }
        }
    }
    false
}
