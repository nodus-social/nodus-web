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
    for absent in [
        "Session style",
        "data-edit-session-style",
        "/settings/styling",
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
