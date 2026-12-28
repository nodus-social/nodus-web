#![recursion_limit = "256"]

//! The page frame both paints render.
//!
//! The SSR host and the browser mount the *same* component tree here: the host turns it into
//! a string, the browser adopts those nodes. That is the one property hydration needs and the
//! reason the frame cannot stay in `nodus-web-client` (wasm-only) or be hand-assembled in
//! `nodus-web-server` (an `inner_html` blob has no node sequence to adopt).
//!
//! The only differences between the two paints are seams, not trees: [`ShellSeed`] carries
//! the values the document already knows, and a `nodus_route::Runtime` answers reads. Both
//! are data, so the rendered markup does not depend on which side built it.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_route::route::{RouteView, Runtime};
use nodus_ui::components::CardRenderer;
use nodus_ui::components::rail::{NoticeDoor, ProfileCardData};
use nodus_ui::components::sidebar::SidebarData;
use nodus_ui::session_style::{PictureTarget, PublishedStyle, SessionStyle, StyleEditor};
use nodus_web::shared::router::Route;
use serde::{Deserialize, Serialize};

/// The browser's own screens, keyed by route.
///
/// `None` means "this document already carries that route's screen": the frame then draws
/// the paint's [`RouteView`] instead. That is what keeps the first render identical to the
/// document the host wrote, while every route a click reaches is drawn by the dispatcher.
pub type ScreenFn = Arc<dyn Fn(Route) -> Option<AnyView> + Send + Sync>;

/// The staff answer the document already holds, so the adopted tree draws the doors the
/// paint drew.
///
/// The inputs are the client's own — `nodus_ui::capabilities::staff_door(extensions,
/// served, eligible)` — answered by the host from the same capability row and the same role
/// read the hand-painted chrome uses. The browser takes them over once its own probes answer,
/// which is why this is a seed and not an instruction: an instance that omits the surface
/// still closes the door after the mount, and one whose role read is refused still opens
/// none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffDoors {
    /// The answer knows the extensions and serves the moderation screens.
    pub moderation: bool,
    /// The answer knows the extensions and serves the administration screens.
    pub administration: bool,
    /// The role read named a staff role, or one whose grant is still missing.
    pub eligible: bool,
}

impl StaffDoors {
    /// Whether the rail draws the Moderation row.
    #[must_use]
    pub fn moderation_door(self) -> bool {
        self.eligible && self.moderation
    }

    /// Whether the rail draws the Administration row.
    #[must_use]
    pub fn administration_door(self) -> bool {
        self.eligible && self.administration
    }

    /// Whether either row survived, which is what draws the card at all.
    #[must_use]
    pub fn drawn(self) -> bool {
        self.moderation_door() || self.administration_door()
    }
}

/// The staff rows, each drawn only while its surface is served.
///
/// Both paints call this: the hand-painted chrome passes its two answers as stored signals,
/// the shell passes the seed's. One function, so the adopted card cannot drift from the
/// painted one — a row whose markup differed by a byte would be a node the browser could not
/// adopt.
///
/// The path is a signal rather than a string because the adopted rail repaints on a
/// navigation: a row captured from the paint's address would keep marking the old section
/// current after a click.
#[must_use]
pub fn staff_doors(
    path: Signal<String>,
    moderation: Signal<bool>,
    administration: Signal<bool>,
) -> AnyView {
    view! {
        {move || {
            moderation.get().then(move || {
                view! {
                    <nodus_ui::RailEntry
                        label="Moderation"
                        href="/moderation"
                        hint="The queue, the accounts and what the server allows"
                        icon=nodus_ui::icons::Icon::Shield
                        active=Signal::derive(move || {
                            nodus_ui::within("/moderation", &path.get())
                        })
                    />
                }
            })
        }}
        {move || {
            administration.get().then(move || {
                view! {
                    <nodus_ui::RailEntry
                        label="Administration"
                        href="/admin"
                        hint="What this instance publishes and allows"
                        icon=nodus_ui::icons::Icon::Globe
                        active=Signal::derive(move || {
                            nodus_ui::within("/admin", &path.get())
                        })
                    />
                }
            })
        }}
    }
    .into_any()
}

/// What the document already knows about the frame.
///
/// Written into the page as `#nodus-shell`, so the client starts its first pass from exactly
/// the values the paint used. A field the host could not answer stays at its default: "not
/// yet known" must hydrate, which it does because both sides draw that state.
///
/// The editor and the callbacks are deliberately not here: they are browser-only handles,
/// not data. [`ShellPage`] fills them with inert shapes on the host and the browser starts
/// from its own real ones, so both sides draw the same nodes without serialising actions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShellSeed {
    /// Whether the reader has a session. The rail exists only for someone who can use it.
    pub signed_in: bool,
    /// The address being shown.
    pub path: String,
    /// The reader's own card, when the paint knew the account.
    pub profile: Option<ProfileCardData>,
    /// The rail's cards. Empty is a drawn, empty state rather than a missing one.
    pub sidebar: SidebarData,
    /// Whether the instance serves notifications. `None` is "not asked yet", which the
    /// painted rail draws as its ordinary door.
    pub notices: Option<NoticeDoor>,
    /// The staff doors, from the capability answer and the role read the paint resolved.
    pub staff: StaffDoors,
    /// Per-account session styling, when one is active.
    pub style: Option<SessionStyle>,
}

/// The frame and one route screen, as one tree.
///
/// `route` is the screen the address names; `runtime` answers its reads. `on_home` is a
/// browser action and changes no markup, so the host passes `None`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn ShellPage(
    seed: ShellSeed,
    runtime: Arc<dyn Runtime>,
    /// A signal, not a value: the rail navigates in place, and the screen must follow.
    route: Signal<Route>,
    card: CardRenderer,
    /// The block above a timeline's posts. Both paints pass the same slot, so the
    /// composer's first frame is the one the document already carries.
    #[prop(optional_no_strip)]
    header: Option<ChildrenFn>,
    /// Goes home without a document load when the app can answer.
    #[prop(optional_no_strip)]
    on_home: Option<Callback<()>>,
    /// The staff answer the browser took over after its first pass. Absent on the host,
    /// which draws the seed's answer: both sides then render the same rows.
    #[prop(optional_no_strip)]
    staff: Option<Signal<StaffDoors>>,
    /// The notice state the browser took over after its first pass. Absent on the host.
    #[prop(optional_no_strip)]
    notices: Option<Signal<Option<NoticeDoor>>>,
    /// The browser's own route table — the screens a click can reach without a document
    /// load. Absent on the host, which has no navigation to answer: the paint is the only
    /// screen there is. A browser passes it and returns `None` for the route this document
    /// already carries, so its first render stays the paint's, node for node.
    #[prop(optional_no_strip)]
    screen: Option<ScreenFn>,
    /// The banners the account on show published, for the frame's gutter tracks.
    ///
    /// The profile screen cannot reach those tracks from inside the centre column, so its
    /// published style is handed to the frame through here. Absent on the host, which has no
    /// transport and therefore draws no published banner — the browser's first render after
    /// hydration is the same absence, because the read answers later.
    #[prop(optional_no_strip)]
    published: Option<Signal<Option<PublishedStyle>>>,
    /// Whether the reader has a session, once the browser's own store has answered. Absent
    /// on the host, which draws the seed's answer.
    #[prop(optional_no_strip)]
    signed_in: Option<Signal<bool>>,
    /// The address being shown, once the browser's router has answered. Absent on the host,
    /// which draws the seed's address.
    #[prop(optional_no_strip)]
    path: Option<Signal<String>>,
    /// The rail's cards, once the browser has read them. Absent on the host.
    #[prop(optional_no_strip)]
    sidebar: Option<Signal<SidebarData>>,
    /// The active session style, including the draft while the editor is open. Absent on the
    /// host, which draws the seed's style.
    #[prop(optional_no_strip)]
    style: Option<Signal<SessionStyle>>,
    /// The reader's own rail card, once the browser knows it. Absent on the host.
    #[prop(optional_no_strip)]
    profile: Option<Signal<Option<ProfileCardData>>>,
    /// The browser's style editor handle. Absent on the host, which installs an inert one so
    /// the paint carries the same nodes the browser adopts.
    #[prop(optional_no_strip)]
    editor: Option<StyleEditor>,
    /// Publish the style draft. Absent on the host, which installs an inert callback for the
    /// same node shape.
    #[prop(optional_no_strip)]
    on_save: Option<Callback<()>>,
    /// Throw the style draft away. Absent on the host, which installs an inert callback.
    #[prop(optional_no_strip)]
    on_cancel: Option<Callback<()>>,
    /// Ask the browser for a picture. Absent on the host, which installs an inert callback.
    #[prop(optional_no_strip)]
    on_pick: Option<Callback<PictureTarget>>,
    /// One line of style editor feedback. Absent on the host, which draws no notice.
    #[prop(optional_no_strip)]
    notice: Option<Signal<Option<String>>>,
) -> impl IntoView {
    let signed_in = signed_in.unwrap_or_else(|| {
        let painted = seed.signed_in;
        Signal::derive(move || painted)
    });
    let path = path.unwrap_or_else(|| Signal::stored(seed.path.clone()));
    let sidebar = sidebar.unwrap_or_else(|| Signal::stored(seed.sidebar.clone()));
    let notices = match notices {
        // The live answer is the browser's; the seed's state is what the paint drew, and
        // `None` there means "not asked", which the rail draws as its ordinary door.
        Some(live) => Some(Signal::derive(move || live.get().unwrap_or_default())),
        None => seed.notices.map(Signal::stored),
    };
    let style = style.or_else(|| seed.style.clone().map(Signal::stored));
    let profile = profile.or_else(|| seed.profile.clone().map(|card| Signal::stored(Some(card))));
    let staff = staff.unwrap_or_else(|| Signal::stored(seed.staff));
    let moderation = Memo::new(move |_| staff.get().moderation_door());
    let administration = Memo::new(move |_| staff.get().administration_door());
    // The card is handed both rows and the signal that decides whether the heading exists,
    // so an answer that flips after the mount hides the card without changing the nodes the
    // paint drew.
    let extra = Some(nodus_ui::ExtraDoors {
        present: Memo::new(move |_| moderation.get() || administration.get()).into(),
        rows: Arc::new(move || staff_doors(path, moderation.into(), administration.into())),
    });

    // The editor and its callbacks are browser actions, but their presence is part of the
    // node tree. The host therefore builds an inactive editor and inert callbacks: the
    // controls are hidden until the browser's own editor opens them, and its first render
    // walks the same nodes the document carries.
    let editor = Some(editor.unwrap_or_else(|| {
        StyleEditor::new(
            RwSignal::new(seed.style.clone().unwrap_or_default()),
            RwSignal::new(false),
        )
    }));
    let on_save = Some(on_save.unwrap_or_else(|| Callback::new(|()| ())));
    let on_cancel = Some(on_cancel.unwrap_or_else(|| Callback::new(|()| ())));
    let on_pick = Some(on_pick.unwrap_or_else(|| Callback::new(|_: PictureTarget| ())));
    let notice = Some(notice.unwrap_or_else(|| Signal::stored(None::<String>)));

    let inner: ChildrenFn = Arc::new(move || {
        let runtime = Arc::clone(&runtime);
        let card = Arc::clone(&card);
        let header = header.clone();
        let screen = screen.clone();
        view! {
            {move || {
                let route = route.get();
                match screen.clone().and_then(|screen| screen(route.clone())) {
                    Some(drawn) => drawn,
                    // No dispatcher, or one that declined this route: the shell draws the
                    // paint's own screen, which is the tree the document carries.
                    None => view! {
                        <RouteView
                            runtime=Arc::clone(&runtime)
                            route=route
                            card=Arc::clone(&card)
                            header=header.clone()
                        />
                    }
                    .into_any(),
                }
            }}
        }
        .into_any()
    });

    // The prop *struct*, not the builder: `extra`, `on_home`, `style`, `profile` and
    // `notices` are `Option`s whose absent state is part of the tree, and the builder's
    // "optional" shorthand erases exactly that distinction.
    nodus_ui::Frame(nodus_ui::FrameProps {
        signed_in,
        path,
        inner,
        extra,
        on_home,
        style,
        profile,
        sidebar,
        notices,
        editor,
        on_save,
        on_cancel,
        on_pick,
        notice,
        published,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodus_ui::capabilities::{Capabilities, provide_serves, staff_door};

    #[test]
    fn a_seed_with_no_staff_answer_draws_no_door() {
        // The default is every screen the lab runs today: the hand-painted chrome of a
        // signed-out reader, and every shell page whose paint resolved no role.
        let none = StaffDoors::default();
        assert!(!none.drawn());
        assert!(!none.moderation_door());
        assert!(!none.administration_door());
    }

    #[test]
    fn the_seed_door_is_the_clients_own_rule() {
        // The client's gate is `staff_door(extensions, served, eligible)`. The seed folds
        // the extension check into the two `served` bits the host already applies
        // (`staff_door_served` in `nodus-web-server`), so what is left to check is that the
        // role is applied in the same place — and only there.
        for extensions in [false, true] {
            for served in [false, true] {
                for eligible in [false, true] {
                    let seeded = StaffDoors {
                        moderation: extensions && served,
                        administration: extensions && served,
                        eligible,
                    };
                    assert_eq!(
                        seeded.moderation_door(),
                        staff_door(extensions, served, eligible),
                        "moderation: extensions={extensions} served={served} eligible={eligible}"
                    );
                    assert_eq!(
                        seeded.administration_door(),
                        staff_door(extensions, served, eligible),
                        "administration: extensions={extensions} served={served} eligible={eligible}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_door_the_answer_omits_stays_shut_whatever_the_role_says() {
        let doors = StaffDoors {
            moderation: false,
            administration: true,
            eligible: true,
        };
        assert!(!doors.moderation_door());
        assert!(doors.administration_door());
        assert!(doors.drawn());
    }

    /// The shell's first client frame must be the tree the host painted, including the
    /// browser-only editor handles and callbacks. `ShellPage` fills both sides' absent
    /// props with the same inert shapes, so passing the live signals seeded from the seed
    /// cannot introduce a node the host did not draw.
    struct EmptyRuntime;

    impl Runtime for EmptyRuntime {
        fn revision(&self) -> Signal<u64> {
            Signal::derive(|| 0)
        }

        fn timeline(
            &self,
            _kind: &nodus_route::route::TimelineKind,
        ) -> nodus_route::route::TimelineReply {
            nodus_route::route::TimelineReply::default()
        }

        fn load_timeline(
            &self,
            _kind: nodus_route::route::TimelineKind,
            _cursor: Option<String>,
            done: Callback<Result<(), String>>,
        ) {
            done.run(Ok(()));
        }

        fn now_millis(&self) -> f64 {
            0.0
        }
    }

    fn card() -> CardRenderer {
        Arc::new(|_status, _gallery| view! { <p>"card"</p> }.into_any())
    }

    fn seed() -> ShellSeed {
        let mut style = SessionStyle::default();
        style.add_module(
            nodus_ui::session_style::ModuleKind::LiveFeed,
            nodus_ui::session_style::ModuleRail::Right,
        );
        style.left.add_slot(
            nodus_ui::session_style::ImageSlot::new(
                "https://cdn.example/left.png",
                Some("Left banner"),
                None,
            )
            .expect("a safe picture"),
        );
        ShellSeed {
            signed_in: true,
            path: "/home".to_owned(),
            profile: Some(ProfileCardData {
                display_name: "Ada".to_owned(),
                emojis: Vec::new(),
                roles: Vec::new(),
                handle: "@ada@example.org".to_owned(),
                avatar_url: String::new(),
                avatar_shape: None,
                href: "/@ada@example.org".to_owned(),
            }),
            sidebar: SidebarData::default(),
            notices: Some(NoticeDoor::Unknown),
            staff: StaffDoors::default(),
            style: Some(style),
        }
    }

    fn header() -> ChildrenFn {
        Arc::new(|| view! { <p data-test-header="">"header"</p> }.into_any())
    }

    fn host_html(seed: ShellSeed, at: Option<Capabilities>) -> String {
        Owner::new().with(move || {
            provide_serves(Signal::stored(at));
            ShellPage(ShellPageProps {
                seed,
                runtime: Arc::new(EmptyRuntime),
                route: Signal::stored(Route::Home),
                card: card(),
                header: Some(header()),
                on_home: None,
                staff: None,
                notices: None,
                screen: None,
                published: None,
                signed_in: None,
                path: None,
                sidebar: None,
                style: None,
                profile: None,
                editor: None,
                on_save: None,
                on_cancel: None,
                on_pick: None,
                notice: None,
            })
            .to_html()
        })
    }

    fn browser_first_frame(seed: ShellSeed, at: Option<Capabilities>) -> String {
        let style = seed.style.clone().unwrap_or_default();
        Owner::new().with(move || {
            provide_serves(Signal::stored(at));
            // The browser handle starts on the empty draft it will fill when the editor opens;
            // its first frame must still be the paint's, whose handle is built from the seed.
            let editor =
                StyleEditor::new(RwSignal::new(SessionStyle::default()), RwSignal::new(false));
            ShellPage(ShellPageProps {
                seed: seed.clone(),
                runtime: Arc::new(EmptyRuntime),
                route: Signal::stored(Route::Home),
                card: card(),
                header: Some(header()),
                on_home: Some(Callback::new(|()| ())),
                staff: Some(Signal::stored(seed.staff)),
                notices: Some(Signal::stored(seed.notices)),
                // The browser's dispatcher declines the route the document painted, so the
                // first frame is the host's own screen; it changes no nodes either way.
                screen: Some(Arc::new(|_: Route| -> Option<AnyView> { None })),
                published: Some(Signal::stored(None)),
                signed_in: Some(Signal::stored(seed.signed_in)),
                path: Some(Signal::stored(seed.path.clone())),
                sidebar: Some(Signal::stored(seed.sidebar.clone())),
                style: Some(Signal::stored(style)),
                profile: Some(Signal::stored(seed.profile.clone())),
                editor: Some(editor),
                on_save: Some(Callback::new(|()| ())),
                on_cancel: Some(Callback::new(|()| ())),
                on_pick: Some(Callback::new(|_| ())),
                notice: Some(Signal::stored(None::<String>)),
            })
            .to_html()
        })
    }

    #[test]
    fn the_browser_first_frame_matches_the_host_paint() {
        // The capability answer is in scope for both paints, as the host paint provides it
        // and the browser reads it back from the island. Mastodon serves Lists and keeps no
        // Libraries, so the rail must omit the refused door on both sides.
        let at = Some(Capabilities::mastodon());
        let mut without_style = seed();
        without_style.style = None;
        for seed in [seed(), without_style] {
            let has_banner = seed.style.is_some();
            let host = host_html(seed.clone(), at.clone());
            let browser = browser_first_frame(seed, at.clone());
            assert_eq!(host, browser);
            assert!(host.contains("href=\"/lists\""), "{host}");
            assert!(!host.contains("href=\"/libraries\""), "{host}");
            assert!(
                host.contains("data-style-editor"),
                "the editor toolbar is painted"
            );
            assert!(
                host.contains("data-style-add-picture"),
                "the picker target is painted"
            );
            assert_eq!(
                host.contains("data-style-slot-edit"),
                has_banner,
                "the banner editor is painted exactly when a banner exists"
            );
            assert!(host.contains("data-style-editing=\"false\""), "{host}");
        }
    }

    #[test]
    fn live_props_move_the_rail_and_fill_its_cards() {
        let seed = seed();
        let profile = ProfileCardData {
            display_name: "Live reader".to_owned(),
            emojis: Vec::new(),
            roles: Vec::new(),
            handle: "@live@example.org".to_owned(),
            avatar_url: String::new(),
            avatar_shape: None,
            href: "/@live@example.org".to_owned(),
        };
        let mut sidebar = SidebarData::default();
        sidebar
            .live_feed
            .push(nodus_ui::components::sidebar::SidebarItem::new(
                "Live item",
                "@ada",
                "/@ada/1",
            ));
        let html = Owner::new().with(|| {
            ShellPage(ShellPageProps {
                seed,
                runtime: Arc::new(EmptyRuntime),
                route: Signal::stored(Route::Home),
                card: card(),
                header: None,
                on_home: None,
                staff: None,
                notices: None,
                screen: None,
                published: None,
                signed_in: None,
                path: Some(Signal::stored("/lists".to_owned())),
                sidebar: Some(Signal::stored(sidebar)),
                style: None,
                profile: Some(Signal::stored(Some(profile))),
                editor: None,
                on_save: None,
                on_cancel: None,
                on_pick: None,
                notice: None,
            })
            .to_html()
        });
        assert!(html.contains("Live reader"), "{html}");
        assert!(html.contains("Live item"), "{html}");
        let lists = anchor_for(&html, "/lists");
        assert!(lists.contains("menu-active"), "{lists}");
        let home = anchor_for(&html, "/home");
        assert!(!home.contains("menu-active"), "{home}");
    }

    #[test]
    fn a_live_editor_handle_opens_the_controls() {
        let seed = seed();
        let style = seed.style.clone().unwrap_or_default();
        let html = Owner::new().with(|| {
            let editor = StyleEditor::new(RwSignal::new(style), RwSignal::new(true));
            ShellPage(ShellPageProps {
                seed,
                runtime: Arc::new(EmptyRuntime),
                route: Signal::stored(Route::Home),
                card: card(),
                header: None,
                on_home: None,
                staff: None,
                notices: None,
                screen: None,
                published: None,
                signed_in: None,
                path: None,
                sidebar: None,
                style: None,
                profile: None,
                editor: Some(editor),
                on_save: Some(Callback::new(|()| ())),
                on_cancel: Some(Callback::new(|()| ())),
                on_pick: Some(Callback::new(|_| ())),
                notice: Some(Signal::stored(None::<String>)),
            })
            .to_html()
        });
        assert!(html.contains("data-style-editing=\"true\""), "{html}");
        assert!(html.contains("data-style-controls=\"region\""), "{html}");
        assert!(html.contains("data-style-slot-edit"), "{html}");
        let save = html
            .find(">Save<")
            .map(|at| &html[..at])
            .unwrap_or_default();
        assert!(
            !save
                .rsplit_once("<button")
                .expect("a save button")
                .1
                .contains("disabled"),
            "the live save handle leaves its button enabled"
        );
    }

    fn anchor_for<'a>(html: &'a str, href: &str) -> &'a str {
        let needle = format!("href=\"{href}\"");
        let at = html
            .find(&needle)
            .unwrap_or_else(|| panic!("no link to {href}: {html}"));
        let start = html[..at].rfind("<a").expect("anchor start");
        let end = html[at..].find('>').expect("anchor end") + at;
        &html[start..=end]
    }
}
