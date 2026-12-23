//! Source-level guard for the GNOME HIG button rules (B4, B5).
//!
//! The audit (`docs/15-hig-conformance.md`, §4 row 3) recorded "selector-level, would
//! catch a style change only if they assert classes": the rule that each view carries
//! one suggested or destructive button lives in painted markup, and a browser test that
//! asserts one view's buttons cannot see the next view's. These tests read the sources
//! instead. A view file may paint at most one filled suggested (`btn-primary`) or
//! destructive (`btn-error`) button; `btn-outline` variants are secondary, so a
//! `btn-outline btn-error` confirmation does not count as a second destructive style.
//!
//! A "view" is a file: the pages crate's components and the web-client's routes each
//! paint one page or one card. Where a file legitimately holds two exclusive states,
//! [`ALLOWED`] names it and says which rule covers it — the list is checked for stale
//! entries, so a fixed file loses its exception instead of keeping it silently.

use std::fs;
use std::path::{Path, PathBuf};

/// A view file the guard must not flag. Keep this list short: every entry is a
/// pair of exclusive paints the HIG allows, not a file that was inconvenient.
const ALLOWED: &[Allow] = &[
    Allow {
        file: "crates/pages/src/pages/settings/sync/dialog.rs",
        why: "one consent in two intents: the card's action and the dialog that confirms \
              the same action never paint together (Enable is suggested, Disable destructive)",
    },
    Allow {
        file: "crates/pages/src/pages/settings/form/filter.rs",
        why: "two components that paint on different settings views: `Add filter` on \
              Filters, `Feature` on Featured tags; each view still has one suggested action",
    },
    Allow {
        file: "crates/pages/src/pages/moderation/media/mod.rs",
        why: "release and delete are two documented outcomes of one review, and the \
              confirmation repeats only the chosen outcome, so one solid style paints at a time",
    },
    Allow {
        file: "crates/pages/src/pages/compose/inline/bar/mod.rs",
        why: "Post and its schedule caret are one split control in one `join`, not two actions",
    },
];

struct Allow {
    /// Suffix of the file path, using `/` separators.
    file: &'static str,
    /// Why the file's two filled buttons are legitimate.
    why: &'static str,
}

#[test]
fn one_suggested_action_per_view() {
    let violations = scan();
    assert!(
        violations.is_empty(),
        "more than one filled suggested/destructive button in {} view(s) \
         (HIG B4: one per view; demote the others to `btn-outline`/`btn-ghost`, \
         or add a documented exception)\n{}",
        violations.len(),
        violations.join("\n")
    );
}

#[test]
fn exceptions_are_still_needed() {
    for allow in ALLOWED {
        let count = count_in(&web_root().join(allow.file));
        assert!(
            count > 1,
            "{}: the exception ({}) is stale: the file now paints {count} filled button(s); \
             remove the entry from ALLOWED",
            allow.file,
            allow.why
        );
    }
}

/// Count the filled suggested/destructive buttons in every view file, reporting each
/// file that paints more than one without an exception.
fn scan() -> Vec<String> {
    let root = web_root();
    let mut files = Vec::new();
    walk(&root.join("crates/pages/src/pages"), &mut files);
    walk(&root.join("crates/web-client/src/routes"), &mut files);

    files
        .into_iter()
        .filter_map(|file| {
            let shown = file
                .strip_prefix(&root)
                .unwrap_or(&file)
                .display()
                .to_string()
                .replace('\\', "/");
            if is_allowed(&shown) {
                return None;
            }
            let count = count_in(&file);
            (count > 1).then(|| format!("{shown}: {count} filled buttons"))
        })
        .collect()
}

/// The filled suggested/destructive buttons in one file. Comment lines and lines that
/// carry an `btn-outline` variant are not painted styles the rule counts.
fn count_in(file: &Path) -> usize {
    let Ok(source) = fs::read_to_string(file) else {
        return 0;
    };
    source
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            !line.starts_with("//") && !line.contains("btn-outline")
        })
        .map(|line| line.matches("btn-primary").count() + line.matches("btn-error").count())
        .sum()
}

fn is_allowed(shown: &str) -> bool {
    ALLOWED.iter().any(|allow| shown == allow.file)
}

/// The web workspace root, two levels above `crates/ui`.
fn web_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/ui is two levels below the workspace")
        .parent()
        .expect("crates/ui is two levels below the workspace")
        .to_path_buf()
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
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}
