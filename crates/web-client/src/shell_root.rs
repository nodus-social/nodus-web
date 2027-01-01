//! The root the browser hydrates when the document was painted by `nodus-shell`.
//!
//! One tree, two paints: the host rendered `nodus_shell::ShellPage` and wrote the seed it
//! used into `#nodus-shell`; this root reads that seed back and renders the same component,
//! so `hydrate_from` finds the node sequence it expects. Anything the shell does not know
//! (the browser's own actions) is a seam, not a difference in markup.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_ui::components::CardRenderer;
use wasm_bindgen::JsCast as _;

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
    crate::state::bridge::social::install_presence_heartbeat();
    router::install();

    let live_card: CardRenderer = Arc::new(|status, gallery| {
        view! { <crate::routes::status::StatusCard status gallery/> }.into_any()
    });
    // During the initial hydration pass (`!ready.get()`), `ShellPage` must hydrate the
    // exact `nodus_ui::status_card::StatusCard` tree that `nodus-server`'s `rows::card`
    // painted (including `before_verbs`/`after_verbs` and signed-in verb slots). Once
    // `ready` flips to `true` in the mount effect, `screens.draw(target)` takes over with
    // `live_card` (`crate::routes::status::StatusCard`).
    let viewer_id = seed
        .signed_in
        .then(|| crate::state::bridge::session_identity().map(|(_, id)| id))
        .flatten();
    let hydrate_card: CardRenderer = Arc::new(move |status, gallery| {
        let initial = status.reblog.as_deref().unwrap_or(&status);
        let age = crate::routes::format::relative_time(&initial.created_at);
        let boosted_age = status
            .reblog
            .as_ref()
            .map(|_| crate::routes::format::relative_time(&status.created_at));
        let author_path = nodus_ui::links::account_path(&initial.account.acct);
        let thread_path = nodus_ui::links::status_path(
            &initial.account.acct,
            &initial.id,
            initial.url.as_deref(),
        );
        let viewer = viewer_id.as_deref();
        let mine = viewer.is_some_and(|v| v == initial.account.id);
        let pinned = initial.pinned.unwrap_or(false);
        let menu_id = StoredValue::new(initial.id.clone());
        let menu: ChildrenFn = Arc::new(move || {
            view! {
                <Show when=move || mine>
                    <nodus_ui::status_menu::StatusMenu
                        id=menu_id.get_value()
                        pinned=pinned
                        on_edit=Callback::new(|()| ())
                        on_delete=Callback::new(|()| ())
                        on_pin=Callback::new(|_| ())
                    />
                </Show>
            }
            .into_any()
        });
        let share: ChildrenFn = Arc::new(|| {
            view! {
                <nodus_ui::status_share::ShareButton
                    copied=Signal::derive(|| false)
                    on_copy=Callback::new(|()| ())
                />
            }
            .into_any()
        });
        let before_verbs = viewer.map(|_| menu);
        let after_verbs = viewer.map(|_| share);
        let signed_in = viewer.is_some().then_some(nodus_route::route::noop());
        let on_open = viewer.map(|_| nodus_route::route::noop());

        nodus_ui::status_card::StatusCard(nodus_ui::status_card::StatusCardProps {
            status,
            age,
            boosted_age,
            author_path,
            thread_path,
            on_navigate: Some(nodus_route::route::noop()),
            on_open,
            on_boost: signed_in,
            on_favourite: signed_in,
            on_bookmark: signed_in,
            on_reply: Some(nodus_route::route::noop()),
            before_verbs,
            after_verbs,
            on_open_media: Some(nodus_route::route::noop()),
            on_vote: Some(nodus_route::route::noop()),
            interactive: true,
            revealed_init: false,
            body: None,
            extra: None,
            reactions: None,
            on_react: None,
            on_unreact: None,
            reactions_note: None,
            picker: None,
            gallery,
            is_thread_focal: false,
        })
        .into_any()
    });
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
    let screens = crate::dispatch::Screens::current(live_card);
    let live_signed_in = screens.signed_in;
    let extensions = crate::state::bridge::supports_extensions();

    crate::app::follow_document_title(route);
    Effect::new(move |_| crate::state::runtime::remember_path(&route.get().path()));

    // The values the paint used start every signal, so the first render is the document's
    // own tree. Each effect then hands the signal to the browser's live answer — never
    // during hydration, where the walk would see a tree the host did not draw.
    let signed_in = RwSignal::new(seed.signed_in);
    let path = RwSignal::new(seed.path.clone());
    let sidebar = RwSignal::new(seed.sidebar.clone());
    let style = RwSignal::new(seed.style.clone().unwrap_or_default());
    let profile = crate::app::rail_profile(seed.profile.clone());

    Effect::new(move |_| {
        let next = live_signed_in.get();
        if signed_in.get_untracked() != next {
            signed_in.set(next);
        }
    });
    Effect::new(move |_| {
        let next = route.get().path();
        if path.get_untracked() != next {
            path.set(next);
        }
    });
    Effect::new(move |_| {
        let next = crate::state::bridge::sidebar::data();
        if sidebar.get_untracked() != next {
            sidebar.set(next);
        }
    });
    {
        let editing = crate::state::bridge::style::editing();
        let draft = crate::state::bridge::style::draft();
        let active = crate::state::bridge::style::active_style_signal();
        Effect::new(move |_| {
            let next = if editing.get() {
                draft.get()
            } else {
                active.get()
            };
            if style.get_untracked() != next {
                style.set(next);
            }
        });
    }

    // The rail's two reads belong to the browser, not to the paint: a document can say
    // that the reader is signed in, but not what their cards or unread count are. Keyed on
    // the `(host, account)` identity so a switch drops the previous account's cards and
    // badge and asks the new account's instance, and gated on the live sign-in signal so
    // signing out hides the rail instead of leaving the adopted one standing.
    let revision = crate::state::bridge::revision();
    let identity = Signal::derive(move || {
        revision.get();
        crate::state::bridge::session_identity()
    });
    Effect::new(move |_| {
        if identity.get().is_some() {
            crate::state::bridge::sidebar::ensure_loaded();
        }
    });
    Effect::new(move |_| {
        if identity.get().is_some() {
            crate::state::bridge::notifications::ensure_loaded();
        }
    });

    // The live stream: the same effect `App` runs, with the route read so a navigation
    // reuses an open stream and leaving the signed-in shell closes it.
    Effect::new(move |_| {
        let _ = route.get();
        if signed_in.get() && extensions.get() {
            crate::state::bridge::stream::start();
        } else {
            crate::state::bridge::stream::stop();
        }
    });

    // The editor is a page, so arriving on its address opens the draft and every other
    // address throws it away — the same rule the mounted root runs.
    Effect::new(move |_| {
        if route.get() == Route::StyleEditor && extensions.get() {
            crate::state::bridge::style::begin_edit();
        } else {
            crate::state::bridge::style::cancel_edit();
        }
    });

    // The screen the document carries: the address the host painted. Until the mount's
    // effects have run, the frame draws that paint and nothing else, because hydration
    // compares the first render against those nodes. Afterwards the dispatcher takes over,
    // so `/home` gets its live composer and tab strip without navigating away and back.
    let ready = RwSignal::new(false);
    Effect::new(move |_| ready.set(true));
    let painted = Route::from_path(&seed.path);
    let screen: nodus_shell::ScreenFn = Arc::new(move |target: Route| {
        if target == painted && !ready.get() {
            return None;
        }
        Some(screens.draw(target))
    });
    let runtime = crate::state::runtime::runtime();
    // The account the address names may have published banners for the frame's gutter
    // tracks, which the profile screen cannot reach from inside the centre column, so the
    // root reads them and hands them to the frame.
    let published = crate::state::bridge::profile_banners::published_for_frame(route);
    // What the host painted above a timeline: the shared static composer, and only that for
    // the hydration pass. The live header arrives with the dispatched screen after the
    // mount's effect hands it over. On a route that has no header slot (`/lists`) the frame
    // ignores this, exactly as the paint did.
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

        // `Screens::current` already asked for the probe, so the seed's answer does not
        // stand for the life of the page; this block only reads its live answer.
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
        Effect::new(move |_| {
            let next = live.get();
            if staff.get_untracked() != next {
                staff.set(next);
            }
        });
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
    Effect::new(move |_| {
        let next = live_notices.get();
        if notices.get_untracked() != next {
            notices.set(next);
        }
    });

    // The lightbox and the phone bar are browser chrome, not part of the shell paint, so
    // they are mounted into `#app` after the adopted frame rather than into its hydrating
    // node sequence. `App` mounts the same two beside its frame.
    Effect::new(move |_| mount_browser_chrome(signed_in));

    let (on_save, on_cancel, on_pick) = crate::app::style_handles();
    view! {
        <nodus_shell::ShellPage
            seed=seed
            runtime=runtime
            route=route
            card=hydrate_card
            header=Some(header)
            on_home=on_home
            screen=Some(screen)
            staff=Some(Signal::derive(move || staff.get()))
            notices=Some(Signal::derive(move || notices.get()))
            published=Some(published)
            signed_in=Some(Signal::derive(move || signed_in.get()))
            path=Some(Signal::derive(move || path.get()))
            sidebar=Some(Signal::derive(move || sidebar.get()))
            style=Some(Signal::derive(move || style.get()))
            profile=Some(profile)
            editor=Some(crate::state::bridge::style::editor())
            on_save=Some(on_save)
            on_cancel=Some(on_cancel)
            on_pick=Some(on_pick)
            notice=Some(Signal::derive(move || crate::state::bridge::style::notice().get()))
        />
    }
}

/// Mounts the browser-only chrome next to the adopted frame.
///
/// The host paints the frame alone, so these children are appended to `#app` after
/// hydration rather than declared in the view tree: a node the document does not carry
/// would make the hydration cursor walk off the end of its parent. The mounted owner lives
/// as long as the document, matching the root it belongs to.
fn mount_browser_chrome(signed_in: RwSignal<bool>) {
    let Some(host) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("app"))
        .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    leptos::mount::mount_to(host, move || {
        view! {
            <Show when=move || signed_in.get()>
                <crate::shell::MobileBar/>
            </Show>
            <crate::media::ImageModal/>
            <crate::ui::toast::ToastHost/>
        }
    })
    .forget();
}
