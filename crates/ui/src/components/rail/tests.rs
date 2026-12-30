//! A rail group is a heading and the doors under it, and either can lose the other.
//!
//! The staff group is the one both paints assemble from a capability answer plus a role, so
//! it is where an empty heading shows up: the doors are correctly dropped and the heading
//! is left naming a section that has nothing in it.

use std::sync::Arc;

use leptos::prelude::*;

use super::{ExtraDoors, Rail};
use crate::capabilities::{Capabilities, Feature, provide_serves, staff_door};
use crate::icons::Icon;
use crate::session_style::{
    BannerRegionKind, ImageSlot, NavItemConfig, NavPlacement, NavRail, SessionStyle, StyleEditor,
};

/// One door, drawn the way the client draws its staff rows.
fn door(label: &'static str, href: &'static str) -> AnyView {
    view! {
        <super::RailEntry
            label=label
            hint=label
            href=href
            icon=Icon::Shield
            active=Signal::derive(|| false)
        />
    }
    .into_any()
}

/// The staff doors a paint builds from the three facts its gate reads.
///
/// The heading's answer and the rows are computed through the same `staff_door` calls, as
/// both paints do: an absent capability must leave neither a door nor the "Staff" heading
/// that would have named it. The third fact is eligibility — positive evidence of a staff
/// role — and not a grant, which the pages behind the door ask for themselves.
fn staff_doors(extensions: bool, served: [bool; 2], eligible: bool) -> ExtraDoors {
    let [moderation, administration] = served;
    ExtraDoors {
        present: Signal::derive(move || {
            staff_door(extensions, moderation, eligible)
                || staff_door(extensions, administration, eligible)
        }),
        rows: Arc::new(move || {
            let moderation = staff_door(extensions, moderation, eligible)
                .then(|| door("Moderation", "/moderation"));
            let administration = staff_door(extensions, administration, eligible)
                .then(|| door("Administration", "/admin"));
            view! { {moderation} {administration} }.into_any()
        }),
    }
}

fn rendered(extra: ExtraDoors) -> String {
    Owner::new().with(|| {
        view! {
            <Rail
                active=Signal::derive(|| "/home".to_owned())
                profile=Signal::derive(|| None)
                extra=Some(extra)
            />
        }
        .to_html()
    })
}

/// An instance that serves neither staff surface draws no doors and no heading.
#[test]
fn absent_staff_capabilities_leave_no_heading() {
    let html = rendered(staff_doors(true, [false, false], true));
    assert!(!html.contains("Staff"), "{html}");
    assert!(!html.contains("Moderation"), "{html}");
    assert!(!html.contains("Administration"), "{html}");
}

/// Both surfaces served by an account with a role: the heading and both doors.
#[test]
fn both_staff_doors_are_drawn_under_their_heading() {
    let html = rendered(staff_doors(true, [true, true], true));
    assert!(html.contains("Staff"), "{html}");
    assert!(html.contains("Moderation"), "{html}");
    assert!(html.contains("Administration"), "{html}");
}

/// Only the moderation surface served: the heading stays with its one door, and the door
/// that was not served does not appear.
#[test]
fn one_staff_door_keeps_the_heading_with_one_door() {
    let html = rendered(staff_doors(true, [true, false], true));
    assert!(html.contains("Staff"), "{html}");
    assert!(html.contains("Moderation"), "{html}");
    assert!(!html.contains("Administration"), "{html}");
}

/// The door's truth table, one row per answer the account's role read can give. The rail is
/// an advertisement, so every arm that is not positive evidence of a staff role draws no
/// door: a room that answers with a refusal is worse than no door at all.
///
/// The grant is deliberately absent from this table. An eligible account that has not granted
/// yet sees the door — that is who the grant button is for — and the page behind it reads the
/// grant itself, so the two facts stay separate.
#[test]
fn the_door_is_drawn_only_on_positive_role_evidence() {
    // (what the read answered, extensions, area served, a door is drawn)
    let table = [
        ("eligible, no grant yet", true, true, true),
        ("eligible, grant in hand", true, true, true),
        ("no role on the account", true, true, false),
        ("role read refused", true, true, false),
        ("role read unsupported", true, true, false),
        ("instance serves no area", true, false, false),
        ("instance speaks no extensions", false, true, false),
    ];
    for (answer, extensions, served, drawn) in table {
        let html = rendered(staff_doors(
            extensions,
            [served, served],
            // The eligibility signal is `false` for every arm but the first two; this is the
            // single bit the rail reads, and the arms above name the reads that produce it.
            matches!(answer, "eligible, no grant yet" | "eligible, grant in hand"),
        ));
        assert_eq!(html.contains("Staff"), drawn, "{answer}: {html}");
        assert_eq!(html.contains("/admin"), drawn, "{answer}: {html}");
        // And never an empty heading: the heading is painted from the same answer the rows are.
        assert_eq!(
            html.contains("Staff"),
            html.contains("/moderation"),
            "{answer}"
        );
    }
}

/// A layout whose Library card holds only doors an instance may refuse, so a paint that
/// serves none of them has nothing left to put under the heading.
fn refusable_library_style() -> SessionStyle {
    let mut style = SessionStyle::default();
    style.nav.rails = vec![NavRail::new("library", "Library")];
    style.nav.items = ["/libraries", "/lists", "/saved/bookmarks"]
        .into_iter()
        .enumerate()
        .map(|(index, path)| NavItemConfig {
            id: format!("library-{index}"),
            label: path.trim_start_matches('/').to_owned(),
            path: path.to_owned(),
            pinned: false,
            placement: NavPlacement::Left,
            rail: String::from("library"),
        })
        .collect();
    style
}

/// Paints the whole rail with a style and one capability answer in scope.
fn painted(style: SessionStyle, at: Capabilities) -> String {
    Owner::new().with(|| {
        provide_serves(Signal::stored(Some(at)));
        view! {
            <Rail
                active=Signal::derive(|| "/libraries".to_owned())
                profile=Signal::derive(|| None)
                extra=None
                style=Signal::stored(style)
            />
        }
        .to_html()
    })
}

/// A Misskey answer with an explicit feature set, independent of the SDK's baseline rows.
fn misskey_with(features: &[Feature]) -> Capabilities {
    Capabilities {
        contract: String::new(),
        provider: nodus_protocol::Provider::Misskey,
        features: nodus_protocol::ActiveFeatures::from_slice(features),
        unknown: Vec::new(),
    }
}

/// The Messages door follows the capability answer: a Misskey instance that serves
/// conversations draws it, and one whose answer omits the name loses the row.
#[test]
fn a_misskey_conversations_answer_gates_the_messages_door() {
    let served = painted(
        SessionStyle::default(),
        misskey_with(&[Feature::Conversations]),
    );
    assert!(served.contains("href=\"/messages\""), "{served}");

    let absent = painted(SessionStyle::default(), misskey_with(&[]));
    assert!(!absent.contains("href=\"/messages\""), "{absent}");
}

/// No staff surfaces and no other group warranted by the instance: the Library card loses
/// its heading exactly as the staff card does, because both ask whether anything survives.
#[test]
fn a_group_whose_only_doors_are_refused_loses_its_heading() {
    let empty = painted(
        refusable_library_style(),
        Capabilities::from_parts("0.1.0", &[]),
    );
    assert!(!empty.contains("Library"), "{empty}");
    assert!(!empty.contains("data-nav-rail="), "{empty}");

    let served = painted(
        refusable_library_style(),
        Capabilities::from_parts("0.1.0", &["libraries".to_owned()]),
    );
    assert!(served.contains("Library"), "{served}");
    assert!(served.contains("data-nav-rail=\"library\""), "{served}");
}

/// A side picture is a banner: the column is the split, and the picture fills it.
///
/// The verbs are built only when an editor is installed, and a reader's paint carries none
/// of them — the same node tree, so both paints agree about what the page offers.
#[test]
fn a_side_banner_fills_its_column_and_offers_its_picture_to_the_editor() {
    let mut style = SessionStyle::default();
    style
        .left
        .add_slot(ImageSlot::new("https://cdn.example/left.png", Some("Left"), None).unwrap());
    let region = Signal::stored(style.left.clone());

    let reading = Owner::new().with(|| {
        view! { <super::SessionBanner region=region kind=BannerRegionKind::Left/> }.to_html()
    });
    assert!(reading.contains("h-full w-full min-w-0 object-cover"));
    assert!(
        !reading.contains("max-h-[70vh]"),
        "a banner has no card's height cap"
    );
    assert!(!reading.contains("data-style-slot-edit"));

    let editing = Owner::new().with(|| {
        view! {
            <super::SessionBanner
                region=region
                kind=BannerRegionKind::Left
                editor=Some(StyleEditor::new(
                    RwSignal::new(style.clone()),
                    RwSignal::new(true),
                ))
            />
        }
        .to_html()
    });
    assert!(
        editing.contains("max-w-[43rem]")
            && editing.contains("xl:col-start-1")
            && !editing.contains("fixed inset-y-0"),
        "the side column is a grid track with a reading-measure cap, not a fixed strip"
    );
    assert!(editing.contains("data-style-slot-edit"));
    assert!(editing.contains("data-style-slot-editor"));
    assert!(editing.contains("data-style-slot-alt"));
    assert!(editing.contains("Replace picture"));
    // The controls are not waiting for `2xl` any more: the column is wide enough at `xl`.
    assert!(!editing.contains("hidden 2xl:flex"));
}

/// The picture handle follows the editing switch, so a reader cannot start a drag outside
/// customization mode.
#[test]
fn a_banner_picture_can_only_be_dragged_while_editing() {
    let mut style = SessionStyle::default();
    style
        .top
        .add_slot(ImageSlot::new("https://cdn.example/top.png", Some("Top"), None).unwrap());

    let reading = Owner::new().with(|| {
        view! {
            <super::SessionBanner
                region=Signal::stored(style.top.clone())
                kind=BannerRegionKind::Top
                editor=Some(StyleEditor::new(
                    RwSignal::new(style.clone()),
                    RwSignal::new(false),
                ))
            />
        }
        .to_html()
    });
    assert!(!reading.contains("draggable=\"true\""), "{reading}");

    let editing = Owner::new().with(|| {
        view! {
            <super::SessionBanner
                region=Signal::stored(style.top.clone())
                kind=BannerRegionKind::Top
                editor=Some(StyleEditor::new(
                    RwSignal::new(style.clone()),
                    RwSignal::new(true),
                ))
            />
        }
        .to_html()
    });
    assert!(editing.contains("draggable=\"true\""), "{editing}");
}

/// A sensitive picture is covered by a reveal the reader has to press.
///
/// The cover is the same node in a reader's paint as in the editor's, and the reveal is a
/// press, not a stored answer: nothing about it is written back into the style.
#[test]
fn a_sensitive_picture_is_covered_until_the_reader_reveals_it() {
    let mut style = SessionStyle::default();
    style.left.add_slot(ImageSlot {
        url: String::from("https://cdn.example/private.png"),
        alt: Some(String::from("Private")),
        media_id: None,
        sensitive: true,
    });
    assert!(
        style.left.slots[0].sensitive,
        "the slot kept its cover flag"
    );
    let html = Owner::new().with(|| {
        view! {
            <super::SessionBanner
                region=Signal::stored(style.left.clone())
                kind=BannerRegionKind::Left
            />
        }
        .to_html()
    });
    assert!(html.contains("data-style-sensitive"), "{html}");
    assert!(html.contains("Sensitive picture"), "{html}");
    assert!(
        html.contains("blur-2xl"),
        "the picture is painted blurred under the cover: {html}"
    );
}

/// Paints the whole rail with one notifications answer and, optionally, a capability answer.
fn painted_notice(door: super::NoticeDoor, served: Option<&[&str]>) -> String {
    Owner::new().with(|| {
        if let Some(names) = served {
            let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
            provide_serves(Signal::stored(Some(Capabilities::from_parts(
                "0.1.0", &names,
            ))));
        }
        view! {
            <Rail
                active=Signal::derive(|| "/home".to_owned())
                profile=Signal::derive(|| None)
                extra=None
                notices=Some(Signal::stored(door))
            />
        }
        .to_html()
    })
}

/// A probe that answered 404 is one failed read, not a capability refusal: the directory
/// road stays in its category, because a transient 404 must not delete a nav destination.
#[test]
fn an_absent_notification_probe_keeps_the_door() {
    let html = painted_notice(super::NoticeDoor::Absent, Some(&["notifications"]));
    assert!(html.contains("href=\"/notifications\""), "{html}");
    assert!(!html.contains("data-notice-bell"), "{html}");
}

/// The capability answer is the only thing that removes the door: when the instance says it
/// serves no notifications, neither the row nor a bell is drawn.
#[test]
fn only_a_capability_refusal_removes_the_notification_door() {
    let html = painted_notice(super::NoticeDoor::Absent, Some(&["lists"]));
    assert!(!html.contains("href=\"/notifications\""), "{html}");
    assert!(!html.contains("data-notice-bell"), "{html}");
}

/// A served notifications surface replaces the catalogue row with the bell; a zero count
/// draws no badge, and a positive count draws it.
#[test]
fn a_served_notification_probe_draws_the_bell_and_its_count() {
    let zero = painted_notice(super::NoticeDoor::Unread(0), Some(&["notifications"]));
    assert!(zero.contains("data-notice-bell"), "{zero}");
    assert!(!zero.contains("data-notice-count"), "{zero}");
    assert_eq!(zero.matches("href=\"/notifications\"").count(), 1, "{zero}");

    let unread = painted_notice(super::NoticeDoor::Unread(3), Some(&["notifications"]));
    let compact: String = unread.split_whitespace().collect();
    assert!(compact.contains("data-notice-count"), "{unread}");
    assert!(compact.contains(">3<"), "{unread}");
}

/// Libraries is a destination of its own; the gear is Settings, and a shelf must not borrow
/// the bookmark (Saved) or the lines (Lists).
#[test]
fn libraries_draws_the_shelf_icon_not_the_settings_gear() {
    assert_eq!(super::icon_of("Libraries"), Icon::Image);
    assert_ne!(super::icon_of("Libraries"), super::icon_of("Settings"));
}

#[test]
fn profile_card_shows_badge_roles_and_escapes_them() {
    use nodus_client_core::model::AccountRole;

    use super::{ProfileCard, ProfileCardData};

    let card = ProfileCardData {
        display_name: "Ada".to_owned(),
        emojis: Vec::new(),
        roles: vec![
            AccountRole {
                name: "18+".to_owned(),
                color: None,
                icon_url: None,
                icon_blurhash: None,
                description: "Adults only".to_owned(),
                badge: true,
            },
            AccountRole {
                name: "<b>Host</b>".to_owned(),
                color: None,
                icon_url: None,
                icon_blurhash: None,
                description: String::new(),
                badge: true,
            },
            AccountRole {
                name: "Descriptive".to_owned(),
                color: None,
                icon_url: None,
                icon_blurhash: None,
                description: String::new(),
                badge: false,
            },
        ],
        handle: "@ada@example.org".to_owned(),
        avatar_url: String::new(),
        avatar_shape: None,
        href: "/@ada@example.org".to_owned(),
    };
    let html =
        Owner::new().with(|| view! { <ProfileCard profile=Signal::stored(Some(card))/> }.to_html());
    assert!(html.contains("18+"), "{html}");
    assert!(html.contains("title=\"Adults only\""), "{html}");
    assert!(!html.contains("<b>Host</b>"), "{html}");
    assert!(html.contains("&lt;b&gt;Host&lt;/b&gt;"), "{html}");
    assert!(!html.contains("Descriptive"), "{html}");
}

/// Moving the staff card to the right rail keeps both staff doors visible when `extra` is
/// passed to `RightRail`.
#[test]
fn right_rail_draws_staff_doors_when_moved_there() {
    let style = SessionStyle {
        staff_rail: crate::session_style::ModuleRail::Right,
        ..SessionStyle::default()
    };
    let extra = staff_doors(true, [true, true], true);
    let html = Owner::new().with(|| {
        view! {
            <super::RightRail
                active=Signal::derive(|| "/home".to_owned())
                style=Signal::stored(style)
                extra=Some(extra)
            />
        }
        .to_html()
    });
    assert!(html.contains("Staff"), "{html}");
    assert!(html.contains("Moderation"), "{html}");
    assert!(html.contains("Administration"), "{html}");
    assert!(html.contains("href=\"/moderation\""), "{html}");
    assert!(html.contains("href=\"/admin\""), "{html}");
}

/// Groups is a Nodus-only surface: hidden in the rail on Mastodon and Misskey, and shown
/// once the instance publishes the `groups` capability.
#[test]
fn the_groups_door_is_gated_on_the_groups_capability() {
    let mastodon = painted(SessionStyle::default(), Capabilities::mastodon());
    assert!(!mastodon.contains("href=\"/groups\""), "{mastodon}");

    let misskey = painted(SessionStyle::default(), Capabilities::misskey());
    assert!(!misskey.contains("href=\"/groups\""), "{misskey}");

    let nodus = painted(
        SessionStyle::default(),
        Capabilities::from_parts("0.1.0", &["groups".to_owned()]),
    );
    assert!(nodus.contains("href=\"/groups\""), "{nodus}");
}
