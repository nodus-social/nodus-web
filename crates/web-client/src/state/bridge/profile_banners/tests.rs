//! What a profile address names before the frame asks for the published style.

use super::address::{AccountAddress, account_address, matches_address};

#[test]
fn a_canonical_address_is_a_handle_for_its_instance() {
    assert_eq!(
        account_address("mastodon.social/Gargron", Some("stub.instance")),
        Some(AccountAddress::Handle {
            host: "mastodon.social".to_owned(),
            name: "Gargron".to_owned(),
        })
    );
    assert_eq!(
        account_address("stub.instance/ada", Some("stub.instance")),
        Some(AccountAddress::Handle {
            host: "stub.instance".to_owned(),
            name: "ada".to_owned(),
        })
    );
}

#[test]
fn an_id_is_used_directly() {
    assert_eq!(
        account_address("1", Some("stub.instance")),
        Some(AccountAddress::Id("1".to_owned()))
    );
    assert_eq!(
        account_address("stub.instance/1", Some("stub.instance")),
        Some(AccountAddress::Id("1".to_owned()))
    );
    assert_eq!(
        account_address("01M7YZM0KN5V1STTJDR6D5EGAW", Some("stub.instance")),
        Some(AccountAddress::Id("01M7YZM0KN5V1STTJDR6D5EGAW".to_owned()))
    );
    // Another instance's numbering is not this instance's id, so it stays a handle.
    assert_eq!(
        account_address("other.instance/1", Some("stub.instance")),
        Some(AccountAddress::Handle {
            host: "other.instance".to_owned(),
            name: "1".to_owned(),
        })
    );
}

#[test]
fn a_bare_handle_belongs_to_the_active_instance() {
    assert_eq!(
        account_address("ada", Some("stub.instance")),
        Some(AccountAddress::Handle {
            host: "stub.instance".to_owned(),
            name: "ada".to_owned(),
        })
    );
    assert_eq!(account_address("ada", None), None);
    assert_eq!(
        account_address("stub.instance/", Some("stub.instance")),
        None
    );
    assert_eq!(account_address("/ada", Some("stub.instance")), None);
}

#[test]
fn a_cached_local_account_answers_an_address_for_the_active_host() {
    assert!(matches_address(
        "ada",
        "stub.instance",
        "ada",
        Some("stub.instance")
    ));
    assert!(matches_address(
        "Ada@stub.instance",
        "stub.instance",
        "ada",
        Some("stub.instance")
    ));
    assert!(!matches_address(
        "ada",
        "other.instance",
        "ada",
        Some("stub.instance")
    ));
}

#[test]
fn a_cached_remote_account_answers_its_own_host() {
    assert!(matches_address(
        "grace@other.instance",
        "other.instance",
        "grace",
        Some("stub.instance")
    ));
    assert!(!matches_address(
        "grace@other.instance",
        "stub.instance",
        "grace",
        Some("stub.instance")
    ));
    assert!(!matches_address(
        "grace@other.instance",
        "other.instance",
        "ada",
        Some("stub.instance")
    ));
}
