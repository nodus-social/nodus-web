use leptos::prelude::*;

use super::forms::MoveDialog;
use super::{AliasItem, MigrationCard, MovedTarget};

fn render(
    signed_in: bool,
    aliases: Vec<AliasItem>,
    moved_to: Option<MovedTarget>,
    error: Option<String>,
) -> String {
    Owner::new().with(|| {
        view! {
            <MigrationCard
                signed_in=signed_in
                aliases=aliases
                moved_to=moved_to
                busy=false
                loaded=true
                error=error
            />
        }
        .to_html()
    })
}

#[test]
fn migration_card_explains_the_empty_list_and_paints_both_forms() {
    let html = render(true, Vec::new(), None, None);
    assert!(html.contains("Account migration"), "{html}");
    assert!(html.contains("No aliases yet"), "{html}");
    assert!(html.contains("Add alias"), "{html}");
    assert!(html.contains("Move account"), "{html}");
    assert!(html.contains("Account allowed to move here"), "{html}");
    assert!(
        html.contains("placeholder=\"old@example.social\""),
        "{html}"
    );
    assert!(!html.contains("Alias this account may move to"), "{html}");
    assert!(!html.contains("heir@example.social"), "{html}");
    assert!(html.contains("data-migration-alias-input"), "{html}");
    assert!(html.contains("data-migration-move-input"), "{html}");
}

#[test]
fn migration_card_explains_being_signed_out_without_forms() {
    let html = render(false, Vec::new(), None, None);
    assert!(
        html.contains("Sign in to manage account migration"),
        "{html}"
    );
    assert!(!html.contains("Add alias"), "{html}");
    assert!(!html.contains("Move account"), "{html}");
}

#[test]
fn a_failed_read_is_not_painted_as_an_empty_list() {
    let html = render(
        true,
        Vec::new(),
        None,
        Some("This instance does not serve account migration.".to_owned()),
    );
    assert!(!html.contains("No aliases yet"), "{html}");
    assert!(html.contains("does not serve account migration"), "{html}");
}

#[test]
fn migration_card_paints_an_alias_row_and_the_server_refusal() {
    let html = render(
        true,
        vec![AliasItem {
            id: "1".to_owned(),
            label: "@heir@example.social".to_owned(),
            unresolved: false,
        }],
        None,
        Some("The target account has not listed you in also_known_as, so it has not agreed to this move".to_owned()),
    );
    assert!(html.contains("@heir@example.social"), "{html}");
    assert!(html.contains("Remove"), "{html}");
    assert!(html.contains("data-migration-alias=\"1\""), "{html}");
    // The attribute is the row's identity in the DOM, not a literal `attr:`-prefixed
    // attribute name: a macro that failed to strip the prefix would still contain the
    // substring above, which is what this pins.
    assert!(!html.contains("attr:"), "{html}");
    assert!(html.contains("has not agreed to this move"), "{html}");
}

#[test]
fn migration_card_marks_an_unresolved_alias_and_hides_the_move_form_once_moved() {
    let html = render(
        true,
        vec![AliasItem {
            id: "https://example.social/users/heir".to_owned(),
            label: "https://example.social/users/heir".to_owned(),
            unresolved: true,
        }],
        Some(MovedTarget {
            label: "@heir@example.social".to_owned(),
            href: Some("/@heir@example.social".to_owned()),
        }),
        None,
    );
    assert!(html.contains("has no profile for this alias yet"), "{html}");
    assert!(html.contains("This account has moved to"), "{html}");
    assert!(html.contains("href=\"/@heir@example.social\""), "{html}");
    assert!(!html.contains("href=\"/accounts/"), "{html}");
    assert!(!html.contains("Move account"), "{html}");
}

#[test]
fn move_confirmation_names_the_target_and_focuses_cancel() {
    let html = Owner::new().with(|| {
        view! {
            <MoveDialog
                confirming=Signal::stored(Some("new@example.social".to_owned()))
                busy=false
                on_cancel=Some(Callback::new(|()| {}))
                on_move=Some(Callback::new(|_: String| {}))
            />
        }
        .to_html()
    });
    assert!(html.contains("Move this account?"), "{html}");
    assert!(html.contains("new@example.social"), "{html}");
    assert!(html.contains("cannot be undone from here"), "{html}");
    assert!(html.contains("id=\"migration-move-cancel\""), "{html}");
    assert!(html.contains("id=\"migration-move-confirm\""), "{html}");
    assert!(html.contains("data-testid=\"migration-move\""), "{html}");
}

#[test]
fn move_form_does_not_ask_for_confirmation_before_the_reader_asks_to_move() {
    let html = render(true, Vec::new(), None, None);
    assert!(!html.contains("Move this account?"), "{html}");
    assert!(html.contains("data-migration-move=\"\""), "{html}");
}

#[test]
fn moved_target_prefers_the_profile_path_and_falls_back_to_the_url() {
    let target = MovedTarget::of(&nodus_client_core::model::MovedAccount {
        id: "https://example.social/users/heir".to_owned(),
        uri: "https://example.social/users/heir".to_owned(),
        url: "https://example.social/@heir".to_owned(),
        username: "heir".to_owned(),
        acct: "heir@example.social".to_owned(),
        domain: "example.social".to_owned(),
    });
    assert_eq!(target.label, "@heir@example.social");
    assert_eq!(target.href.as_deref(), Some("/@heir@example.social"));

    let unresolved = MovedTarget::of(&nodus_client_core::model::MovedAccount {
        id: String::new(),
        uri: String::new(),
        url: "https://example.social/@heir".to_owned(),
        username: String::new(),
        acct: String::new(),
        domain: String::new(),
    });
    assert_eq!(unresolved.label, "https://example.social/@heir");
    assert_eq!(
        unresolved.href.as_deref(),
        Some("https://example.social/@heir")
    );
}
