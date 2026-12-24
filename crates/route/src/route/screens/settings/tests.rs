//! Settings copy that must stay free of the removed per-account customization surfaces.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use leptos::prelude::*;
use nodus_ui::session_style::{ImageSlot, SessionStyle};

use super::{SettingsScreen, SettingsScreenProps};
use crate::pages::settings::nav::SettingsSection;
use crate::route::{Runtime, SessionView, TimelineKind, TimelineReply};

fn style_with_banner() -> SessionStyle {
    let mut style = SessionStyle::default();
    let slot = ImageSlot::new("https://social.test/media/1/banner", None, Some("1"))
        .expect("a safe picture");
    style.top.slots.push(slot);
    style
}

struct SettingsRuntime {
    session: Option<SessionView>,
    style: SessionStyle,
    asked: Arc<AtomicBool>,
}

impl SettingsRuntime {
    fn new(session: Option<SessionView>) -> Self {
        Self {
            session,
            style: style_with_banner(),
            asked: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Runtime for SettingsRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
        TimelineReply {
            items: Vec::new(),
            cursor: None,
            held: true,
            unavailable: false,
        }
    }

    fn load_timeline(
        &self,
        _kind: TimelineKind,
        _cursor: Option<String>,
        _done: Callback<Result<(), String>>,
    ) {
    }

    fn session(&self) -> Option<SessionView> {
        self.session.clone()
    }

    fn session_style(&self) -> SessionStyle {
        self.asked.store(true, Ordering::Relaxed);
        self.style.clone()
    }

    fn now_millis(&self) -> f64 {
        0.0
    }
}

fn render(section: SettingsSection, runtime: Arc<SettingsRuntime>) -> (String, Arc<AtomicBool>) {
    let asked = Arc::clone(&runtime.asked);
    let html =
        Owner::new().with(|| SettingsScreen(SettingsScreenProps { runtime, section }).to_html());
    (html, asked)
}

/// The same screen painted under one capability answer, as `document::with_serves` hands it
/// over for a reader on a known protocol.
fn render_under(
    section: SettingsSection,
    runtime: Arc<SettingsRuntime>,
    at: nodus_ui::capabilities::Capabilities,
) -> String {
    Owner::new().with(|| {
        nodus_ui::capabilities::provide_serves(Signal::stored(Some(at)));
        SettingsScreen(SettingsScreenProps { runtime, section }).to_html()
    })
}

#[test]
fn profile_offers_no_profile_banner_customization() {
    let (html, asked) = render(
        SettingsSection::Profile,
        Arc::new(SettingsRuntime::new(None)),
    );

    assert!(html.contains("Sensitive media"), "{html}");
    for absent in [
        "Profile banners",
        "Top banner",
        "Edit top banner",
        "Edit left side banner",
        "Edit right side banner",
        "data-edit-profile-banner",
        "data-profile-banners-settings",
    ] {
        assert!(!html.contains(absent), "{absent} still on Profile: {html}");
    }
    assert!(
        !asked.load(Ordering::Relaxed),
        "Profile settings asked for a session style: {html}"
    );
}

#[test]
fn appearance_offers_no_session_style_customization() {
    let (html, asked) = render(
        SettingsSection::Appearance,
        Arc::new(SettingsRuntime::new(None)),
    );

    assert!(
        html.contains("Appearance preferences here stay in this browser"),
        "{html}"
    );
    assert!(html.contains("Automatically translate posts"), "{html}");
    assert!(html.contains("disabled"), "{html}");
    // The layout editor is a page of its own and the section links to it; what it must not
    // carry is the per-account customization card that used to live here.
    assert!(html.contains(r#"href="/settings/styling/editor"#), "{html}");
    assert!(
        html.contains("Open layout &amp; appearance editor"),
        "{html}"
    );
    for absent in [
        "Session style",
        "data-edit-session-style",
        "Active session style thumbnail",
    ] {
        assert!(
            !html.contains(absent),
            "{absent} still on Appearance: {html}"
        );
    }
    assert!(
        !asked.load(Ordering::Relaxed),
        "Appearance settings asked for a session style: {html}"
    );
}

/// The editor saves through the Nodus extension surface, so the paint a Mastodon session
/// gets says so instead of drawing a door the editor would refuse to open.
#[test]
fn appearance_gates_the_layout_editor_on_the_extension_surface() {
    use nodus_ui::capabilities::Capabilities;

    let served = render_under(
        SettingsSection::Appearance,
        Arc::new(SettingsRuntime::new(None)),
        Capabilities::from_parts("0.1.0", &["sync_token".to_owned()]),
    );
    assert!(
        served.contains(r#"href="/settings/styling/editor"#),
        "{served}"
    );

    let refused = render_under(
        SettingsSection::Appearance,
        Arc::new(SettingsRuntime::new(None)),
        Capabilities::mastodon(),
    );
    assert!(
        !refused.contains(r#"href="/settings/styling/editor"#),
        "{refused}"
    );
    assert!(
        refused.contains("The visual editor is served by Nodus"),
        "{refused}"
    );
}

#[test]
fn account_settings_draw_no_banner_thumbnail() {
    let runtime = Arc::new(SettingsRuntime::new(Some(SessionView {
        host: "social.test".to_owned(),
        account_id: "1".to_owned(),
        acct: "alice".to_owned(),
    })));
    let (html, asked) = render(SettingsSection::Account, runtime);

    assert!(html.contains("alice"), "{html}");
    assert!(html.contains("on screen"), "{html}");
    assert!(!html.contains("data-account-thumbnail"), "{html}");
    assert!(!html.contains("Active session style thumbnail"), "{html}");
    assert!(
        !html.contains("https://social.test/media/1/banner"),
        "{html}"
    );
    assert!(
        !asked.load(Ordering::Relaxed),
        "Account settings asked for a session style: {html}"
    );
}

#[test]
fn account_settings_print_each_handle_once_behind_one_at() {
    for (acct, expected) in [
        ("alice", "@alice"),
        ("alice@remote.example", "@alice@remote.example"),
        ("@alice@remote.example", "@alice@remote.example"),
    ] {
        let runtime = Arc::new(SettingsRuntime::new(Some(SessionView {
            host: "social.test".to_owned(),
            account_id: "1".to_owned(),
            acct: acct.to_owned(),
        })));
        let (html, _) = render(SettingsSection::Account, runtime);

        assert!(
            html.contains(&format!("<dd class=\"truncate\">{expected}</dd>")),
            "session handle {expected} missing for {acct}: {html}"
        );
        assert_eq!(
            html.matches(&format!(">{expected}<")).count(),
            2,
            "session card and accounts card should both print {expected} for {acct}: {html}"
        );
        assert!(!html.contains("@@"), "doubled @ for {acct}: {html}");
    }
}

#[test]
fn profile_settings_paint_the_disabled_local_tag_editor_for_a_local_account() {
    let runtime = Arc::new(SettingsRuntime::new(Some(SessionView {
        host: "social.test".to_owned(),
        account_id: "1".to_owned(),
        acct: "ada".to_owned(),
    })));
    let (html, asked) = render(SettingsSection::Profile, runtime);

    assert!(html.contains("data-profile-tags"), "{html}");
    assert!(html.contains("data-tags-editable=\"true\""), "{html}");
    assert!(html.contains("Add a tag"), "{html}");
    assert!(html.contains("Save tags"), "{html}");
    assert!(html.contains("0 / 16"), "{html}");
    assert!(html.contains("disabled"), "{html}");
    assert!(
        !asked.load(Ordering::Relaxed),
        "the tag editor asked for a session style: {html}"
    );
}

#[test]
fn profile_settings_explain_that_remote_accounts_cannot_edit_tags() {
    let runtime = Arc::new(SettingsRuntime::new(Some(SessionView {
        host: "social.test".to_owned(),
        account_id: "1".to_owned(),
        acct: "ada@remote.example".to_owned(),
    })));
    let (html, asked) = render(SettingsSection::Profile, runtime);

    assert!(html.contains("data-profile-tags"), "{html}");
    assert!(html.contains("data-tags-editable=\"false\""), "{html}");
    assert!(
        html.contains("can only be edited on local accounts"),
        "{html}"
    );
    assert!(!html.contains("Add a tag"), "{html}");
    assert!(!html.contains("Save tags"), "{html}");
    assert!(
        !asked.load(Ordering::Relaxed),
        "the tag editor asked for a session style: {html}"
    );
}
