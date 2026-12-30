use leptos::prelude::*;
use nodus_client_core::model::{AdminAccount, Invite, RegistrationPolicy};

use super::{InviteDraft, RegistrationsPage};

fn policy() -> RegistrationPolicy {
    RegistrationPolicy {
        registrations_open: true,
        approval_required: true,
        require_email_confirmation: false,
        invites_enabled: true,
        updated_at: Some("2026-12-01T00:00:00Z".to_owned()),
        updated_by: Some("ada".to_owned()),
    }
}

fn invite() -> Invite {
    Invite {
        id: "inv-1".to_owned(),
        code: "abc123".to_owned(),
        url: "https://instance.test/auth/register?code=abc123".to_owned(),
        created_by: "ada".to_owned(),
        max_uses: 5,
        uses: 2,
        expires_at: Some("2026-12-05T00:00:00Z".to_owned()),
        note: "friends".to_owned(),
        created_at: "2026-12-01T00:00:00Z".to_owned(),
    }
}

fn render(
    policy: Option<RegistrationPolicy>,
    invites: Vec<Invite>,
    write: Option<bool>,
    administrator: Option<bool>,
) -> String {
    Owner::new().with(|| {
        view! {
            <RegistrationsPage
                items=Signal::stored(Vec::<AdminAccount>::new())
                busy=Signal::stored(false)
                error=Signal::stored(None::<String>)
                policy=Signal::stored(policy)
                invites=Signal::stored(invites)
                invite_draft=Some(Signal::stored(InviteDraft::default()))
                write=write.map(Signal::stored)
                administrator=administrator.map(Signal::stored)
                on_refresh=Callback::new(|()| ())
                on_decide=Callback::new(|(_id, _allow): (String, bool)| ())
                on_save_policy=Callback::new(|_draft: RegistrationPolicy| ())
                on_create_invite=Callback::new(|()| ())
                on_copy_invite=Callback::new(|_url: String| ())
                on_revoke_invite=Callback::new(|_id: String| ())
            />
        }
        .to_html()
    })
}

fn tag_with(html: &str, needle: &str) -> String {
    let at = html
        .find(needle)
        .unwrap_or_else(|| panic!("missing {needle}: {html}"));
    let start = html[..at].rfind('<').unwrap_or(0);
    let end = html[at..].find('>').map_or(html.len(), |end| at + end + 1);
    html[start..end].to_owned()
}

#[test]
fn renders_policy_controls_invitation_form_and_approval_queue() {
    let html = render(Some(policy()), vec![invite()], Some(true), Some(true));

    for label in [
        "Registration policy",
        "Open registrations",
        "Require administrator approval",
        "Require email confirmation",
        "Allow invite links",
        "Save policy",
        "Invitations",
        "Create invitation",
        "Max uses",
        "Expires in hours",
        "Note",
        "Waiting for Approval",
    ] {
        assert!(html.contains(label), "missing {label}: {html}");
    }
    assert!(
        html.contains("https://instance.test/auth/register?code=abc123"),
        "{html}"
    );
    assert!(html.contains("abc123"), "{html}");
    assert!(html.contains("2 / 5 uses"), "{html}");
    assert!(html.contains("Expires 2026-12-05"), "{html}");
    assert!(html.contains("friends"), "{html}");
    assert!(html.contains("Copy link"), "{html}");
    assert!(html.contains("Revoke"), "{html}");
    assert!(html.contains("Last written by ada."), "{html}");
    assert!(!html.contains("invitations cannot be minted"), "{html}");
    assert!(
        !html.contains("disabled"),
        "enabled controls must not be disabled: {html}"
    );
}

#[test]
fn a_moderator_without_the_admin_role_sees_the_policy_note_and_disabled_controls() {
    let html = render(Some(policy()), vec![invite()], Some(true), Some(false));

    assert!(html.contains(crate::props::ADMIN_ONLY), "{html}");
    assert!(!html.contains(crate::props::NO_WRITE), "{html}");
    for needle in [
        "id=\"registration-policy-open\"",
        "id=\"registration-policy-approval\"",
        "id=\"registration-policy-email\"",
        "id=\"registration-policy-invites\"",
        "data-testid=\"registration-policy-save\"",
        "data-testid=\"invite-create\"",
        "data-testid=\"invite-copy\"",
        "data-testid=\"invite-revoke\"",
    ] {
        let tag = tag_with(&html, needle);
        assert!(
            tag.contains("disabled"),
            "{needle} should be disabled: {tag}"
        );
    }
}

#[test]
fn a_grant_without_admin_write_sees_the_write_note_and_disabled_controls() {
    let html = render(Some(policy()), vec![invite()], Some(false), Some(true));

    assert!(html.contains(crate::props::NO_WRITE), "{html}");
    assert!(!html.contains(crate::props::ADMIN_ONLY), "{html}");
    for needle in [
        "id=\"registration-policy-open\"",
        "data-testid=\"registration-policy-save\"",
        "data-testid=\"invite-create\"",
        "data-testid=\"invite-copy\"",
        "data-testid=\"invite-revoke\"",
    ] {
        let tag = tag_with(&html, needle);
        assert!(
            tag.contains("disabled"),
            "{needle} should be disabled: {tag}"
        );
    }
}

#[test]
fn an_unanswered_policy_is_named_and_save_stays_disabled() {
    let html = render(None, Vec::new(), Some(true), Some(true));

    assert!(
        html.contains("did not answer with a registration policy"),
        "{html}"
    );
    assert!(html.contains("No invitations yet."), "{html}");
    let save = tag_with(&html, "data-testid=\"registration-policy-save\"");
    assert!(save.contains("disabled"), "{save}");
}

#[test]
fn an_invitation_draft_defaults_to_one_use_and_validates_its_fields() {
    let draft = InviteDraft::default();
    assert_eq!(draft.max_uses, "1");
    assert_eq!(draft.parsed(), Ok((1, None)));
    assert_eq!(
        InviteDraft {
            max_uses: "3".to_owned(),
            expires_in_hours: "12".to_owned(),
            note: "friends".to_owned(),
        }
        .parsed(),
        Ok((3, Some(12)))
    );
    assert!(
        InviteDraft {
            max_uses: "0".to_owned(),
            ..InviteDraft::default()
        }
        .parsed()
        .is_err()
    );
    assert!(
        InviteDraft {
            max_uses: "1".to_owned(),
            expires_in_hours: "-5".to_owned(),
            note: String::new(),
        }
        .parsed()
        .is_err()
    );
}
