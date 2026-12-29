//! The gate itself: one answer per protocol, and the door each one draws.

use super::*;

/// A Nodus answer as `/api/v1/meta` publishes it: the backend's `FEATURES` names.
fn nodus(features: &[&str]) -> Capabilities {
    let names = features
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    Capabilities::from_parts("0.1.0", &names)
}

/// A server that serves everything this crate can name: every row's own spelling, which is
/// also the check that a row cannot be added with a name `from_parts` refuses.
fn full_nodus() -> Capabilities {
    let names = Surface::all()
        .iter()
        .map(|surface| surface.name().to_owned())
        .collect::<Vec<_>>();
    Capabilities::from_parts("0.1.0", &names)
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

/// Every surface against the three answers, as the probes decided them:
/// `(surface, nodus, mastodon, misskey)`. Nodus is a server publishing the full list; the
/// two baselines are the SDK's rows, which answer whether the server has the route at all.
const SURFACES: &[(Surface, bool, bool, bool)] = &[
    (Surface::Feed, true, false, false),
    (Surface::Admin, true, true, true),
    (Surface::Moderation, true, true, true),
    (Surface::Lists, true, true, true),
    // Libraries and Groups are Nodus's own: neither probed baseline has either route.
    (Surface::Libraries, true, false, false),
    (Surface::Groups, true, false, false),
    (Surface::Filters, true, true, false),
    (Surface::Bookmarks, true, true, false),
    (Surface::Favourites, true, true, true),
    (Surface::Scheduled, true, true, false),
    (Surface::Notifications, true, true, true),
    (Surface::Announcements, true, true, true),
    (Surface::Search, true, true, true),
    (Surface::Directory, true, true, true),
    (Surface::Markers, true, true, false),
    (Surface::Conversations, true, true, true),
    // The pages inside the two staff areas. Their baselines are the SDK's probed rows: a
    // Mastodon instance has most of these consoles and no escalation, protocol or topology
    // one, and a Misskey instance has neither escalation nor appeals.
    (Surface::AdminAnnouncements, true, true, true),
    (Surface::AdminAudit, true, true, true),
    (Surface::AdminDomains, true, true, false),
    (Surface::AdminEmail, true, true, false),
    (Surface::AdminEscalation, true, false, false),
    (Surface::AdminFederation, true, false, true),
    (Surface::AdminOverview, true, true, true),
    (Surface::AdminProtocol, true, false, false),
    (Surface::AdminReplies, true, true, false),
    (Surface::AdminRules, true, true, true),
    (Surface::AdminScanners, true, false, false),
    (Surface::AdminSettings, true, true, true),
    (Surface::AdminTopology, true, false, false),
    (Surface::ModerationAccounts, true, true, true),
    (Surface::ModerationAppeals, true, true, false),
    (Surface::ModerationFederation, true, true, true),
    (Surface::ModerationFlags, true, false, false),
    (Surface::ModerationMedia, true, false, false),
    (Surface::ModerationRegistrations, true, true, true),
    (Surface::ModerationReports, true, true, true),
    (Surface::ModerationRules, true, false, false),
];

/// The three answers a gate has to hold for: our own list, and the two baselines the SDK
/// probed. What the surfaces are worth is the point — a door the server serves is drawn, and
/// nothing else is, on every row — the sixteen areas and the twenty-one pages inside the two
/// staff ones.
#[test]
fn the_three_answers_gate_every_surface() {
    assert_eq!(SURFACES.len(), Surface::all().len());
    for surface in Surface::all() {
        assert!(
            SURFACES.iter().any(|(row, ..)| *row == *surface),
            "{surface:?} is missing from the table"
        );
    }

    let nodus = full_nodus();
    let mastodon = Capabilities::mastodon();
    // The `conversations` baseline correction lands in the SDK separately; adding it here
    // pins the gate's read without depending on which checkout carries that row.
    let mut misskey = Capabilities::misskey();
    misskey.features.insert(Feature::Conversations);
    for &(surface, in_nodus, in_mastodon, in_misskey) in SURFACES {
        assert_eq!(surface.served(&nodus), in_nodus, "nodus {}", surface.name());
        assert_eq!(
            surface.served(&mastodon),
            in_mastodon,
            "mastodon {}",
            surface.name()
        );
        assert_eq!(
            surface.served(&misskey),
            in_misskey,
            "misskey {}",
            surface.name()
        );
    }
}

/// The regression the completed vocabulary removes. While the enum could not spell the name,
/// `served` answered `true` for it on the Misskey baseline, so a Misskey session drew
/// bookmarks its server answers with a 404. The door is gone, and the path still names the
/// surface, which is what makes the gate reach it.
#[test]
fn a_misskey_session_draws_no_bookmarks() {
    let misskey = Capabilities::misskey();
    assert_eq!(
        Surface::of_path("/saved/bookmarks"),
        Some(Surface::Bookmarks)
    );
    assert!(!Surface::Bookmarks.served(&misskey));
    assert!(!admits(Some(&misskey), Surface::Bookmarks));
}

/// A server that still lists the retired `drive` name is not an error: the name is ignored
/// and the media library remains the only surface for the account's uploads.
#[test]
fn a_legacy_drive_feature_does_not_name_a_surface() {
    let old = nodus(&["drive", "lists"]);
    assert!(Surface::Lists.served(&old));
    assert_eq!(Surface::of_path("/drive"), None);
}

/// Misskey's chat history serves direct conversations; the gate draws the Messages door
/// from the capability answer rather than from the provider.
#[test]
fn a_misskey_conversations_answer_draws_the_messages_door() {
    let misskey = misskey_with(&[Feature::Conversations]);
    assert_eq!(Surface::of_path("/messages"), Some(Surface::Conversations));
    assert!(Surface::Conversations.served(&misskey));
    assert!(admits(Some(&misskey), Surface::Conversations));
}

/// A Nodus instance that serves lists but not libraries draws the first and explains the
/// second, and an answer nobody asked for yet hides nothing.
#[test]
fn an_absent_name_hides_its_door_and_unknown_hides_nothing() {
    let at = nodus(&["lists", "favourites", "notifications"]);
    assert!(Surface::Lists.served(&at));
    assert!(!Surface::Libraries.served(&at));
    // Nothing asked yet: the door stays, because a missing answer is not a refusal.
    assert!(admits(None, Surface::Libraries));
    assert!(admits(Some(&at), Surface::Lists));
    assert!(!admits(Some(&at), Surface::Libraries));
}

/// A page inside an area the instance does serve, which it does not serve itself, draws one
/// sentence naming that page — not a blank screen, and not the whole area's sentence.
#[test]
fn an_unserved_page_inside_a_served_area_names_itself() {
    use leptos::prelude::*;
    let props = UnservedPageProps {
        surface: Surface::AdminTopology,
    };
    let html = Owner::new().with(|| UnservedPage(props).to_html());
    assert!(
        html.contains("This instance does not serve the topology view."),
        "{html}"
    );
    // The sentence names the screen, not the area: the area is here, and the reader is
    // standing in it.
    assert!(
        !html.contains("does not serve its administration API"),
        "{html}"
    );
}

/// The page a reader lands on for an absent surface says so, and still offers the way out of
/// it: no toast, no failure.
#[test]
fn the_absent_surface_paints_an_explanation() {
    use leptos::prelude::*;
    let props = UnsupportedSurfaceProps {
        surface: Surface::Lists,
    };
    let html = Owner::new().with(|| UnsupportedSurface(props).to_html());
    assert!(html.contains("Lists"), "{html}");
    assert!(
        html.contains("This instance does not serve lists."),
        "{html}"
    );
    assert!(html.contains("href=\"/home\""), "{html}");
}

/// The layout editor is stored in the Nodus extension surface, so the door to it follows the
/// extension question: drawn while the answer is unknown, refused by either probed baseline.
#[test]
fn the_extension_surface_is_offered_only_where_the_answer_says_nodus() {
    assert!(admits_extensions(None));
    assert!(admits_extensions(Some(&nodus(&["admin"]))));
    assert!(!admits_extensions(Some(&Capabilities::mastodon())));
    assert!(!admits_extensions(Some(&Capabilities::misskey())));
}

/// A profile stops at the gate on both sides of the reader: no reader means no transport,
/// and a Nodus answer without `style_public` means the endpoint would only 404.
#[test]
fn an_absent_style_public_capability_reads_nothing() {
    let without = nodus(&["feed_accounts"]);
    assert!(!reads_public_banners(Some(&without), true));
    assert!(!reads_public_banners(None, false));
    assert!(reads_public_banners(None, true));
    assert!(reads_public_banners(Some(&nodus(&["style_public"])), true));
}
