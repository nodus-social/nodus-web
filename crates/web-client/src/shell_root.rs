//! The root the browser hydrates when the document was painted by `nodus-shell`.
//!
//! One tree, two paints: the host rendered `nodus_shell::ShellPage` and wrote the seed it
//! used into `#nodus-shell`; this root reads that seed back and renders the same component,
//! so `hydrate_from` finds the node sequence it expects. Anything the shell does not know
//! (the browser's own actions) is a seam, not a difference in markup.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_ui::components::CardRenderer;
use nodus_ui::session_style::PublishedStyle;

use crate::router::{self, Route};

/// The shell, as the document described it.
///
/// `seed` is read from `#nodus-shell` before the mount; a document without one starts from
/// the same defaults the host would have used for a value it could not answer.
#[component]
pub fn ShellRoot(seed: nodus_shell::ShellSeed) -> impl IntoView {
    // The same installs `App` makes before its first render: the SDK must exist (the seed
    // and the island have already been read in `boot`) and the rail's clicks must navigate.
    crate::state::bridge::init();
    router::install();

    // The rail's two reads belong to the browser, not to the paint: a document can say
    // that the reader is signed in, but not what their cards or unread count are. The
    // seed's "not asked yet" is honest for the first frame, but without these reads it
    // is also the last one, so the bell the paint could not know about never appears.
    // `App` starts the same two reads for the same reason.
    let signed_in = seed.signed_in;
    Effect::new(move |_| {
        if signed_in {
            crate::state::bridge::sidebar::ensure_loaded();
        }
    });
    Effect::new(move |_| {
        if signed_in {
            crate::state::bridge::notifications::ensure_loaded();
        }
    });

    let card: CardRenderer =
        Arc::new(|status| view! { <crate::routes::status::StatusCard status/> }.into_any());
    // `on_home` changes no markup: it is an action the host cannot have, so passing it is
    // not a divergence — hydration only compares nodes.
    let on_home = Some(Callback::new(|()| router::navigate(Route::Home)));
    // The router's own signal, so a rail click repaints the screen inside the adopted frame
    // instead of only changing the address. Read it here, in the root's owner: created lazily
    // inside the screen's reactive block it would belong to that block and be disposed with
    // it, panicking on the next navigation.
    let current = router::route();
    let route = Signal::derive(move || current.get());
    // The same route table `App` draws from, and the same capability answers behind it, so a
    // screen reached by a click is the one the mounted root would render — including the
    // consoles, which `RouteView` refuses without the capability row that `Screens` provides.
    let screens = crate::dispatch::Screens::current(card.clone());
    // The screen the document carries: the address the host painted. Until the reader leaves
    // it, the frame draws that paint and nothing else, because hydration compares the first
    // render against those nodes.
    let painted = Route::from_path(&seed.path);
    let left = RwSignal::new(false);
    let watched = painted.clone();
    Effect::new(move |_| {
        if route.get() != watched {
            // One way: coming back to the painted address is a navigation like any other, and
            // the mounted root's screen is what it lands on.
            left.set(true);
        }
    });
    let screen: nodus_shell::ScreenFn = Arc::new(move |target: Route| {
        if target == painted && !left.get() {
            return None;
        }
        Some(screens.draw(target))
    });
    let runtime = crate::state::runtime::runtime();
    // The account the address names may have published banners for readers. They are drawn
    // in the frame's gutter tracks, which the profile screen cannot reach from inside the
    // centre column, so the root reads them and hands them to the frame; the profile's own
    // read of the same URL joins this one through the bridge's cache rather than fetching
    // twice. The callback is owned by the root, not by an effect run: the capability answer
    // re-runs the effect, and one minted inside it would be disposed before the read answers.
    let published = RwSignal::new(None::<PublishedStyle>);
    let banners = crate::state::bridge::profile_banners::reader();
    let serving = crate::state::bridge::capabilities::serves();
    let asked = StoredValue::new(None::<String>);
    let answered = Callback::new(move |style: Option<PublishedStyle>| published.set(style));
    Effect::new(move |_| {
        let id = match route.get() {
            Route::Account(id) if !id.is_empty() => Some(id),
            _ => None,
        };
        let Some(id) = id else {
            asked.set_value(None);
            published.set(None);
            return;
        };
        if !nodus_ui::capabilities::reads_public_banners(serving.get().as_ref(), true) {
            asked.set_value(None);
            published.set(None);
            return;
        }
        if asked.get_value().as_deref() == Some(id.as_str()) {
            return;
        }
        asked.set_value(Some(id.clone()));
        // The previous account's banners must not stand in for this one's while its read is
        // in flight.
        published.set(None);
        banners.load.run((id, answered));
    });
    // What the host painted above a timeline: the shared static composer, and only that — the
    // live composer and its tab strip arrive with the dispatched screen after a navigation.
    // On a route that has no header slot (`/lists`) the frame ignores this, exactly as the
    // paint did.
    let painted_path = seed.path.clone();
    let header: ChildrenFn = Arc::new(move || {
        view! {
            <nodus_pages::pages::compose::inline::StaticComposer
                active=Signal::derive({
                    let path = painted_path.clone();
                    move || path.clone()
                })
            />
        }
        .into_any()
    });

    // The document answered the staff and notice questions so its paint could draw them; the
    // browser asks the same questions itself, and only its answers may change the adopted
    // tree. Both start at the seed's value, so the first render is the paint's, and an effect
    // (which runs after the mount) hands them to the live answer — which is how a refused
    // role read still closes the doors and a capability row that omits a surface still takes
    // it away.
    let staff = RwSignal::new(seed.staff);
    let notices = RwSignal::new(seed.notices);
    #[cfg(feature = "admin")]
    {
        use nodus_ui::capabilities::{Surface, staff_door};

        // The same probe `App` asks for: without it nothing on `/home` would ever read the
        // role, and the seed's answer would stand for the life of the page.
        crate::state::bridge::admin::ensure_standing();
        let extensions = crate::state::bridge::supports_extensions();
        let eligible = crate::state::bridge::admin::may_enter();
        let moderation_served = crate::state::bridge::capabilities::served(Surface::Moderation);
        let administration_served = crate::state::bridge::capabilities::served(Surface::Admin);
        let live = Signal::derive(move || nodus_shell::StaffDoors {
            moderation: staff_door(extensions.get(), moderation_served.get(), eligible.get()),
            administration: staff_door(
                extensions.get(),
                administration_served.get(),
                eligible.get(),
            ),
            eligible: eligible.get(),
        });
        Effect::new(move |_| staff.set(live.get()));
    }
    let live_notices = Signal::derive(
        move || match crate::state::bridge::notifications::available().get() {
            None => Some(nodus_ui::NoticeDoor::Unknown),
            Some(false) => Some(nodus_ui::NoticeDoor::Absent),
            Some(true) => Some(nodus_ui::NoticeDoor::Unread(
                crate::state::bridge::notifications::unread().get(),
            )),
        },
    );
    Effect::new(move |_| notices.set(live_notices.get()));

    view! {
        <nodus_shell::ShellPage
            seed=seed
            runtime=runtime
            route=route
            card=card
            header=Some(header)
            on_home=on_home
            screen=Some(screen)
            staff=Some(Signal::derive(move || staff.get()))
            notices=Some(Signal::derive(move || notices.get()))
            published=Some(Signal::derive(move || published.get()))
        />
    }
}
