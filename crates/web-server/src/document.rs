//! The HTML a reader sees before any wasm runs.
//!
//! This is a *server-painted* page, not a hydrated Leptos tree: the same `index.html`
//! contract (one stylesheet, one module script, `data-theme`), the statuses as real markup,
//! and a JSON island the client adopts so it does not re-fetch what the server already
//! asked for. Hydration proper can come later; what matters first is that the first paint
//! is content rather than a spinner.
//!
//! Two rules hold the design together, both from `nodus-backend/docs/06-ssr.md`:
//!
//! - **No token in the output.** Not in the markup, not in the island. The island carries
//!   data and a cursor.
//! - **Unknown is not a default.** When the server has no session it paints the signed-out
//!   page; it never paints one account's page and lets the client swap it.

use leptos::prelude::Owner;
use leptos::tachys::html::element::InnerHtmlAttribute as _;
use leptos::tachys::view::RenderHtml as _;
use leptos::tachys::view::any_view::IntoAny as _;

use nodus_client_core::model::{Context, Status};

// The rows live beside the page builders: they are the parts a page is made of, and they are
// the only place markup is produced for them.

/// The assets `trunk` produced. Discovered at startup, because the names carry content
/// hashes: writing them down here would mean a stale page after every build.
#[derive(Debug, Clone)]
pub struct Assets {
    pub script: String,
    pub wasm: String,
    /// The stylesheet's path, kept so a deploy that changes only the CSS is visible.
    pub stylesheet: Option<String>,
    /// The stylesheet's contents, inlined into every page. One request fewer before
    /// the first paint, and no second asset whose hash can go stale during a deploy.
    pub stylesheet_css: Option<String>,
}

impl Assets {
    /// Whether the files this build discovered are still the ones on disk.
    ///
    /// `Caddy` serves `/srv/nodus` from the filesystem, so a static deploy replaces both the
    /// script and the wasm while this process keeps serving. Without this check the page
    /// keeps naming the previous bundle, the browser asks for a file that no longer exists,
    /// and the wasm never boots — the document stays server-painted and looks like SSR
    /// having replaced CSR.
    #[must_use]
    pub fn stale(&self, dist: &std::path::Path) -> bool {
        if !asset_file(dist, &self.wasm).is_file() || !asset_file(dist, &self.script).is_file() {
            return true;
        }
        self.stylesheet
            .as_ref()
            .is_some_and(|path| !asset_file(dist, path).is_file())
    }

    /// Find the bundle in a `dist` directory. Falls back to trunk's stable names so a
    /// misconfigured path produces a page that still works rather than a 404 loop.
    pub fn discover(dist: &std::path::Path) -> Self {
        let mut script = None;
        let mut wasm = None;
        let mut stylesheet = None;
        let mut stylesheet_css = None;
        if let Ok(entries) = std::fs::read_dir(dist) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = std::path::Path::new(&name);
                let is_js = path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("js"));
                let is_css = path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("css"));
                let is_wasm = path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("wasm"));
                if name.starts_with("nodus-web") && is_js {
                    script = Some(format!("/{name}"));
                } else if name.starts_with("nodus-web") && is_wasm {
                    wasm = Some(format!("/{name}"));
                } else if name.starts_with("tailwind") && is_css {
                    stylesheet = Some(format!("/{name}"));
                    stylesheet_css = std::fs::read_to_string(entry.path()).ok();
                }
            }
        }
        Self {
            script: script.unwrap_or_else(|| "/nodus-web.js".to_owned()),
            wasm: wasm.unwrap_or_else(|| "/nodus-web_bg.wasm".to_owned()),
            stylesheet,
            stylesheet_css,
        }
    }
}

/// The file on disk a discovered asset names.
///
/// Discovered names keep the leading `/` the document serves them at, and `Path::join`
/// treats a rooted path as replacing `dist` — so checking `/nodus-web.js` looked at the
/// filesystem root, never found a file, and marked every request stale.
fn asset_file(dist: &std::path::Path, url_path: &str) -> std::path::PathBuf {
    dist.join(url_path.trim_start_matches('/'))
}

/// The social metadata a public page advertises to link unfurlers.
///
/// Open Graph and Twitter's card tags are what a chat client or another platform reads
/// when someone pastes a Nodus link; the plain `description` and `canonical` keep the
/// page legible to search engines too.
#[derive(Debug, Clone, Default)]
pub struct SocialMeta {
    /// The headline shown in a card; the document title is the fallback.
    pub title: Option<String>,
    /// One or two sentences of plain text describing the page.
    pub description: String,
    /// Pictures for the card: one for most apps, two to four become an image gallery on
    /// Discord and similar unfurlers that render multiple `og:image` tags.
    pub images: Vec<String>,
    /// The canonical address of the page.
    pub url: Option<String>,
    /// Open Graph object type: `article`, `profile` or `website`.
    pub kind: &'static str,
    /// A Discord component-embed JSON payload, when the page carries an image gallery.
    /// Discord shows up to ten images from its Media Gallery component where plain
    /// `og:image` tags stop at four.
    pub discord_component: Option<String>,
}

/// The default description every page without its own carries.
const DEFAULT_DESCRIPTION: &str = "Nodus — a Mastodon client.";

/// Escapes text for HTML attributes and text nodes.
///
/// Status bodies are not escaped here any more: they are rewritten by [`crate::html`],
/// which keeps the parts of Mastodon's markup that a post is made of.
/// The Nodus host instance this deployment serves, when configured.
pub(crate) fn instance_host() -> Option<String> {
    std::env::var("NODUS_INSTANCE_HOST")
        .ok()
        .map(|host| host.trim().to_owned())
        .filter(|host| !host.is_empty())
}

fn instance_meta() -> String {
    match instance_host() {
        Some(host) => format!(
            r#"<meta name="nodus-instance-host" content="{}">"#,
            escape(&host)
        ),
        None => String::new(),
    }
}

/// Escapes text for HTML attributes and text nodes.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// The island: what the client should adopt rather than fetch.
#[derive(Debug, serde::Serialize)]
pub struct Island<'a> {
    pub which: &'a str,
    pub statuses: &'a [Status],
    pub cursor: Option<&'a str>,
    /// What this host serves, once per document, so the first client render gates on the
    /// same answer the server painted with instead of waiting for a probe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<serde_json::Value>,
}

/// The capability answer as the island carries it, when this host has one.
///
/// The serialized answer keeps `provider` and `contract` beside `features`; only the
/// `features` array is replaced by the names the host published, in its own order. A
/// typed set iterates in declaration order, which is not the endpoint's order, and the
/// client compares this list to the endpoint's answer.
fn capabilities_island(host: &str) -> Option<serde_json::Value> {
    let at = crate::capabilities::answer_for(host)?;
    let mut answer = serde_json::to_value(&at).ok()?;
    if let Some(names) = crate::capabilities::published_names_for(host) {
        answer["features"] = serde_json::json!(names);
    }
    Some(answer)
}

/// Adds the capability answer to an island built by `pages` as a plain JSON value.
///
/// A page with no answer (anonymous, or a failed read) keeps the island it had: unknown is
/// not a refusal, and the client still has its probe.
fn with_capabilities(json: String, host: &str) -> String {
    let Some(capabilities) = capabilities_island(host) else {
        return json;
    };
    let Ok(mut island) = serde_json::from_str::<serde_json::Value>(&json) else {
        return json;
    };
    if let Some(object) = island.as_object_mut() {
        object.insert("capabilities".to_owned(), capabilities);
    }
    serde_json::to_string(&island).unwrap_or(json)
}

/// The minimal `#nodus-page` seed for a hand-painted signed-in page.
///
/// The hand-painted shell and error pages gate their chrome on the answer server-side, but
/// carry no adoptable page data. Seeding only the capability answer keeps the browser's
/// first render on the same answer the paint used instead of probing again and drawing
/// different doors; a public paint, or a host with no answer yet, gets no island at all.
pub(crate) fn capability_seed(host: &str) -> Option<String> {
    let capabilities = capabilities_island(host)?;
    Some(serde_json::json!({ "capabilities": capabilities }).to_string())
}

/// The signed-in reader, as a painted page needs them.
///
/// The server holds no SDK account for the reader: what it has is the session it proved at
/// sign-in, with the display name and avatar read in that same request. This is that,
/// shaped for the rail card the browser builds from its own account — plain data, so the
/// shared rail component draws both paints.
#[derive(Debug, Clone, Default)]
pub struct Reader {
    pub host: String,
    pub account_id: String,
    pub acct: String,
    pub display_name: String,
    pub avatar: String,
}

impl Reader {
    /// A reader known only by handle, for screens whose address names the account.
    #[must_use]
    pub fn of_handle(acct: &str) -> Self {
        let host = acct.rsplit_once('@').map_or("", |(_, host)| host);
        Self {
            host: host.to_owned(),
            account_id: String::new(),
            acct: acct.to_owned(),
            ..Self::default()
        }
    }

    /// The rail's picture of this reader, with the browser's own rules: a blank display
    /// name prints the handle, and the card links to the reader's handle path, not to this
    /// host's numbering.
    #[must_use]
    pub fn card(&self) -> nodus_ui::components::rail::ProfileCardData {
        use nodus_web::shared::handles::{host_of_acct, name_of_acct};

        // A session's `acct` is already fully qualified (`name@host`); the browser's account
        // reports a bare local name. Splitting it here keeps the painted handle identical to
        // the one the client draws instead of doubling the host.
        let host = host_of_acct(&self.acct).unwrap_or(&self.host);
        let name = name_of_acct(&self.acct);
        let qualified = format!("{name}@{host}");
        let handle = nodus_ui::display_handle(&qualified);
        nodus_ui::components::rail::ProfileCardData {
            display_name: nodus_ui::display_name(&self.display_name, &qualified),
            // The server's session row carries the reader's name and avatar, not their
            // custom emoji or roles: the rail draws the plain name until the browser's
            // account read fills those lists.
            emojis: Vec::new(),
            roles: Vec::new(),
            handle,
            avatar_url: self.avatar.clone(),
            avatar_shape: None,
            // The rail outlives a session switch, so it names the account by handle instead
            // of by this host's numbering. The account belongs to the session host, which is
            // where a bare handle resolves while that session stays open.
            href: link_hosts_for(instance_host().as_deref(), Some(self), None)
                .account_path(&self.acct),
        }
    }
}

impl From<&crate::session::Session> for Reader {
    fn from(session: &crate::session::Session) -> Self {
        Self {
            host: session.host.clone(),
            account_id: session.account_id.clone(),
            acct: session.acct.clone(),
            display_name: session.display_name.clone(),
            avatar: session.avatar.clone(),
        }
    }
}

/// Whether a staff door should be painted for `surface`.
///
/// `None` is permissive because the render has no account to ask about or the one answer
/// failed; `Some` must be a Nodus extension answer that serves the surface. The client's
/// staff rail applies the same extension check before its role check, because Mastodon's
/// baseline says its admin route exists even though these Nodus screens do not.
fn staff_door_served(
    at: Option<&nodus_ui::capabilities::Capabilities>,
    surface: nodus_ui::capabilities::Surface,
) -> bool {
    use nodus_ui::capabilities::admits;

    at.is_none_or(|at| at.knows_extensions() && admits(Some(at), surface))
}

/// The staff and notice answers a shell seed carries for `reader`.
///
/// The capability answer is the one the hand-painted chrome reads, gated the same way, and
/// `staff` is the role answer the caller already resolved — so the adopted tree draws exactly
/// the doors the paint drew, and the browser's own probes then take the same three inputs
/// over. Notices are seeded as "not asked yet": the unread count is a browser read, and that
/// is the state both paints draw the same way.
pub(crate) fn shell_answers(
    reader: &Reader,
    staff: bool,
) -> (nodus_shell::StaffDoors, Option<nodus_ui::NoticeDoor>) {
    use nodus_ui::capabilities::Surface;

    let at = crate::capabilities::answer_for(&reader.host);
    (
        nodus_shell::StaffDoors {
            moderation: staff_door_served(at.as_ref(), Surface::Moderation),
            administration: staff_door_served(at.as_ref(), Surface::Admin),
            eligible: staff,
        },
        Some(nodus_ui::NoticeDoor::Unknown),
    )
}

/// The two doors a moderator has, each already filtered by the capability answer.
///
/// The booleans are the same ones that decided whether the card is drawn at all, so the
/// heading and the rows below it cannot disagree about which doors survived the gate. The
/// rows themselves come from `nodus_shell::staff_doors`, the one the adopted shell tree
/// draws, so the painted card and the hydrated one are the same nodes.
fn staff_doors(
    path: leptos::prelude::Signal<String>,
    moderation: bool,
    administration: bool,
) -> leptos::prelude::AnyView {
    use leptos::prelude::Signal;

    nodus_shell::staff_doors(
        path,
        Signal::stored(moderation),
        Signal::stored(administration),
    )
}

/// The link hosts for one paint, with the Nodus host taken explicitly.
///
/// `reader` is the signed-in reader when the paint has one: a bare handle resolves at the
/// session's instance, and its reads come from there. Without a reader, `source_host`
/// names the instance an unsigned public page was read from, while a bare handle still
/// resolves at the deployment host; a paint with neither keeps the deployment host for both,
/// matching the browser's `LinkHosts::for_session`.
pub(crate) fn link_hosts_for(
    web_host: Option<&str>,
    reader: Option<&Reader>,
    source_host: Option<&str>,
) -> nodus_ui::links::LinkHosts {
    if let Some(reader) = reader {
        return nodus_ui::links::LinkHosts::for_session(web_host, Some(reader.host.as_str()));
    }
    match source_host {
        Some(source) => nodus_ui::links::LinkHosts::new(web_host, Some(source)),
        None => nodus_ui::links::LinkHosts::for_session(web_host, None),
    }
}

/// The link hosts for one paint, using this deployment's configured host.
pub(crate) fn link_hosts(
    reader: Option<&Reader>,
    source_host: Option<&str>,
) -> nodus_ui::links::LinkHosts {
    link_hosts_for(instance_host().as_deref(), reader, source_host)
}

/// Put the link hosts in scope for the component tree painted under `reader`.
pub(crate) fn provide_links(reader: Option<&Reader>, source_host: Option<&str>) {
    nodus_ui::links::provide_links(link_hosts(reader, source_host));
}

/// Put the link hosts in scope for a tree painted with an explicit web host (tests).
pub(crate) fn provide_links_for_web(
    web_host: Option<&str>,
    reader: Option<&Reader>,
    source_host: Option<&str>,
) {
    nodus_ui::links::provide_links(link_hosts_for(web_host, reader, source_host));
}

/// Runs a paint inside an owner carrying the capability answer for `reader`.
///
/// The hand-painted chrome and every shell paint draw the same `Frame` and `RouteView`,
/// whose doors read [`nodus_ui::capabilities::serves`]. Providing the answer here, from the
/// one host lookup, keeps a shell paint from drawing the permissive `None` doors the
/// browser's first frame will not when the island carries this reader's answer.
pub(crate) fn with_serves<R>(
    reader: Option<&Reader>,
    draw: impl FnOnce(Option<&nodus_ui::capabilities::Capabilities>) -> R,
) -> R {
    with_serves_for_web(instance_host().as_deref(), reader, draw)
}

/// [`with_serves`] with the Nodus host supplied explicitly for a test paint.
pub(crate) fn with_serves_for_web<R>(
    web_host: Option<&str>,
    reader: Option<&Reader>,
    draw: impl FnOnce(Option<&nodus_ui::capabilities::Capabilities>) -> R,
) -> R {
    use leptos::prelude::{Owner, Signal};

    // The capability answer for this reader, looked up from the value `resolve` cached before
    // the paint. `None` is not "nothing is served": it means this page has no account to ask
    // about (public chrome) or the one read failed. Both paint permissively, which is the
    // behaviour the doors had before the server knew any better.
    let at = reader.and_then(|reader| crate::capabilities::answer_for(&reader.host));
    Owner::new().with(|| {
        // The answer in scope for every gate below, including "none": a page with no account
        // to ask about and the browser's first frame (no answer yet) must paint the same,
        // because the browser hydrates this tree.
        nodus_ui::capabilities::provide_serves(Signal::stored(at.clone()));
        // The same hosts the browser's root provides, from the session this paint has.
        provide_links_for_web(web_host, reader, None);
        draw(at.as_ref())
    })
}

fn chrome_with_style(
    signed_in: bool,
    staff: bool,
    path: &str,
    inner: &str,
    style: Option<&nodus_ui::session_style::SessionStyle>,
    reader: Option<&Reader>,
) -> String {
    use leptos::prelude::{IntoAny, Signal};
    use nodus_ui::capabilities::Surface;

    // The frame, the rail and the icons come from `nodus-view`, the same components the
    // browser mounts. That is the whole point: two templates drift, one tree cannot.
    let path = path.to_owned();
    let door_path = path.clone();
    let inner = inner.to_owned();
    let style_prop = style.cloned().map(Signal::stored);
    let staff = signed_in && staff;
    with_serves(reader, move |at| {
        let moderation_door = staff && staff_door_served(at, Surface::Moderation);
        let administration_door = staff && staff_door_served(at, Surface::Admin);
        // A staff card with no doors under it is not a section: it is an empty heading, so the
        // same two booleans that pick the rows decide whether the card is drawn.
        let staff_doors_shown = moderation_door || administration_door;
        let body = inner.clone();
        nodus_ui::Frame(nodus_ui::FrameProps {
            signed_in: Signal::derive(move || signed_in),
            path: Signal::derive({
                let path = path.clone();
                move || path.clone()
            }),
            inner: std::sync::Arc::new(move || {
                leptos::html::div().inner_html(body.clone()).into_any()
            }),
            on_home: None,
            style: style_prop,
            // The same card the browser draws, from the session's own account rather than
            // from a store the server does not have.
            profile: reader.map(|reader| Signal::stored(Some(reader.card()))),
            // The editor belongs to the browser: a server render has no draft to arrange and
            // no way to save it, so the painted page carries no handles.
            editor: None,
            on_pick: None,
            notice: None,
            on_save: None,
            on_cancel: None,
            // The rail's cards are reads the browser makes; the painted rail is the
            // navigation it already knows, and the card list arrives with hydration.
            sidebar: nodus_ui::components::sidebar::SidebarData::default().into(),
            // The unread count is a browser read; a painted rail offers the door as it
            // always has, and the client replaces it once it knows whether the instance
            // serves notifications at all.
            notices: None,
            // Published banners are a browser read; the paint draws none, and the browser's
            // first render after hydration is the same absence.
            published: None,
            extra: staff_doors_shown.then(move || nodus_ui::ExtraDoors {
                present: Signal::stored(staff_doors_shown),
                rows: std::sync::Arc::new(move || {
                    staff_doors(
                        Signal::stored(door_path.clone()),
                        moderation_door,
                        administration_door,
                    )
                }),
            }),
        })
        .to_html()
    })
}

fn chrome(signed_in: bool, staff: bool, path: &str, inner: &str) -> String {
    chrome_with_style(signed_in, staff, path, inner, None, None)
}

/// The composer and the timeline tabs, drawn by the crate the client draws with.
///
/// The controls are the real ones, with verbs that do nothing until the wasm mount
/// brings the editor and the account's own SDK. The tab strip takes the route's path,
/// not the request's: Home lives at `/home`, and its siblings below it.
fn timeline_header(active: &str) -> String {
    use leptos::prelude::*;

    let here = active.to_owned();
    Owner::new().with(|| {
        nodus_pages::pages::compose::inline::StaticComposer(
            nodus_pages::pages::compose::inline::live::StaticComposerProps {
                active: Signal::derive(move || here.clone()),
                limit: 500,
            },
        )
        .to_html()
    })
}

/// The signed-in home page, painted.
#[cfg(test)]
pub fn home(
    assets: &Assets,
    acct: &str,
    staff: bool,
    statuses: &[Status],
    cursor: Option<&str>,
) -> String {
    home_with_style(
        assets,
        &Reader::of_handle(acct),
        staff,
        statuses,
        cursor,
        None,
        false,
    )
}

/// The signed-in home page, painted with the active account's `SessionStyle`.
pub fn home_with_style(
    assets: &Assets,
    reader: &Reader,
    staff: bool,
    statuses: &[Status],
    cursor: Option<&str>,
    style: Option<&nodus_ui::session_style::SessionStyle>,
    hydrated: bool,
) -> String {
    shell_feed_with_style(
        assets,
        reader,
        staff,
        "home",
        "Home",
        "/home",
        nodus_web::shared::router::Route::Home,
        statuses,
        cursor,
        style,
        hydrated,
    )
}

/// A primary timeline painted as the shell tree the browser can adopt.
///
/// The sibling of [`home_with_style`] for the two timelines the client draws through the
/// same screen: Local and Federated differ from Home only by `which`, the route the tab
/// strip marks, and the address the document says it is showing.
#[expect(
    clippy::too_many_arguments,
    reason = "renders a feed document from request, session, fetched timeline data, and style"
)]
pub fn feed_page_with_style(
    assets: &Assets,
    reader: &Reader,
    staff: bool,
    which: &str,
    title: &str,
    path: &str,
    statuses: &[Status],
    cursor: Option<&str>,
    style: Option<&nodus_ui::session_style::SessionStyle>,
    hydrated: bool,
) -> String {
    shell_feed_with_style(
        assets,
        reader,
        staff,
        which,
        title,
        path,
        timeline_route(which),
        statuses,
        cursor,
        style,
        hydrated,
    )
}

/// One timeline's shell paint: the hand-painted chrome without the switch, the adoptable
/// tree with it.
///
/// The ordinary paint stays the hand-painted chrome. The shell paint is the one the browser
/// can adopt, and it is opt-in with the same switch that marks the document: turning
/// hydration on for a timeline must not change the page every other request sees. The switch
/// is read at the request boundary (`hydrating`) so this paint, and the test that pins it, do
/// not depend on the process environment.
#[expect(
    clippy::too_many_arguments,
    reason = "renders a feed document from request, session, fetched timeline data, and style"
)]
fn shell_feed_with_style(
    assets: &Assets,
    reader: &Reader,
    staff: bool,
    which: &str,
    title: &str,
    path: &str,
    route: nodus_web::shared::router::Route,
    statuses: &[Status],
    cursor: Option<&str>,
    style: Option<&nodus_ui::session_style::SessionStyle>,
    hydrated: bool,
) -> String {
    if !hydrated {
        return feed_with_style(
            assets, reader, staff, which, title, path, statuses, cursor, style,
        );
    }

    let statuses: Vec<Status> = statuses
        .iter()
        .cloned()
        .map(|mut status| {
            nodus_ui::html::sanitize_status(&mut status);
            status
        })
        .collect();
    let island = serde_json::to_string(&Island {
        which,
        statuses: &statuses,
        cursor,
        capabilities: capabilities_island(&reader.host),
    })
    .unwrap_or_else(|_| format!("{{\"which\":\"{which}\",\"statuses\":[],\"cursor\":null}}"));
    let (staff, notices) = shell_answers(reader, staff);
    let seed = nodus_shell::ShellSeed {
        signed_in: true,
        path: path.to_owned(),
        profile: Some(reader.card()),
        style: style.cloned(),
        staff,
        notices,
        ..nodus_shell::ShellSeed::default()
    };
    let runtime =
        crate::runtime::StaticRuntime::page_for(reader, statuses, cursor.map(str::to_owned));
    let body = with_serves(Some(reader), |_| {
        use leptos::prelude::*;

        let viewer = reader.account_id.clone();
        let card: nodus_ui::components::card_renderer::CardRenderer =
            std::sync::Arc::new(move |status, gallery| {
                crate::rows::status_card_view(&status, Some(&viewer), gallery)
            });
        let header_path = path.to_owned();
        let header: ChildrenFn = std::sync::Arc::new(move || {
            view! {
                <nodus_pages::pages::compose::inline::StaticComposer
                    active=Signal::derive({
                        let path = header_path.clone();
                        move || path.clone()
                    })
                />
            }
            .into_any()
        });
        nodus_shell::ShellPage(nodus_shell::ShellPageProps {
            seed: seed.clone(),
            runtime,
            route: Signal::stored(route.clone()),
            card,
            header: Some(header),
            on_home: None,
            staff: None,
            notices: None,
            // The host has no navigation to answer: the paint is the only screen.
            screen: None,
            // No transport, so no published banners: the browser adds them after its read.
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
    });
    page_of_shell(
        assets,
        reader,
        title,
        &body,
        Some(island),
        style,
        &seed,
        hydrated,
    )
}

/// The route a timeline's `which` names; Home is the fallback the island already uses.
fn timeline_route(which: &str) -> nodus_web::shared::router::Route {
    match which {
        "local" => nodus_web::shared::router::Route::Local,
        "federated" => nodus_web::shared::router::Route::Federated,
        _ => nodus_web::shared::router::Route::Home,
    }
}

/// A timeline page, painted: the same header, the same cards, the same island.
///
/// `which` is the client's own name for the timeline, so the island it adopts is the page
/// the reader is looking at rather than the home one.
#[cfg(test)]
#[expect(
    clippy::too_many_arguments,
    reason = "renders a feed document from request, session, and fetched timeline data"
)]
pub fn feed(
    assets: &Assets,
    acct: &str,
    staff: bool,
    which: &str,
    title: &str,
    path: &str,
    statuses: &[Status],
    cursor: Option<&str>,
) -> String {
    feed_with_style(
        assets,
        &Reader::of_handle(acct),
        staff,
        which,
        title,
        path,
        statuses,
        cursor,
        None,
    )
}

/// A timeline page painted with the active account's `SessionStyle`.
#[expect(
    clippy::too_many_arguments,
    reason = "renders a feed document from request, session, fetched timeline data, and style"
)]
pub fn feed_with_style(
    assets: &Assets,
    reader: &Reader,
    staff: bool,
    which: &str,
    title: &str,
    path: &str,
    statuses: &[Status],
    cursor: Option<&str>,
    style: Option<&nodus_ui::session_style::SessionStyle>,
) -> String {
    let statuses: Vec<Status> = statuses
        .iter()
        .cloned()
        .map(|mut status| {
            nodus_ui::html::sanitize_status(&mut status);
            status
        })
        .collect();
    let island = serde_json::to_string(&Island {
        which,
        statuses: &statuses,
        cursor,
        capabilities: capabilities_island(&reader.host),
    })
    .unwrap_or_else(|_| format!("{{\"which\":\"{which}\",\"statuses\":[],\"cursor\":null}}"));
    let body = Owner::new().with(|| {
        provide_links(Some(reader), None);
        let route = timeline_route(which);
        let card: nodus_ui::components::card_renderer::CardRenderer =
            std::sync::Arc::new(|status, gallery| {
                crate::rows::status_card_view(&status, None, gallery)
            });
        let header: leptos::prelude::ChildrenFn = {
            let heading = timeline_header(path);
            std::sync::Arc::new(move || leptos::html::div().inner_html(heading.clone()).into_any())
        };
        nodus_route::route::RouteView(nodus_route::route::RouteViewProps {
            runtime: crate::runtime::StaticRuntime::page_for(
                reader,
                statuses,
                cursor.map(str::to_owned),
            ),
            route,
            card,
            header: Some(header),
            banner: None,
        })
        .to_html()
    });
    page_with_style(
        assets,
        &format!("{title} · {}", reader.acct),
        &chrome_with_style(true, staff, path, &body, style, Some(reader)),
        Some(&island),
        style,
        false,
    )
}

/// A thread rendered with the active account's `SessionStyle`.
#[must_use]
pub fn thread_page_with_style(
    assets: &Assets,
    reader: &Reader,
    staff: bool,
    status: &Status,
    context: &Context,
    style: Option<&nodus_ui::session_style::SessionStyle>,
) -> String {
    let paint = |status: &Status| -> Status {
        let mut painted = status.clone();
        nodus_ui::html::sanitize_status(&mut painted);
        painted
    };
    let painted_context = Context {
        ancestors: context.ancestors.iter().map(&paint).collect(),
        descendants: context.descendants.iter().map(&paint).collect(),
    };
    crate::pages::render_thread_with_style(
        assets,
        reader,
        staff,
        &paint(status),
        &painted_context,
        style,
    )
}

/// Paints a page that is already a rendered component tree.
///
/// The client's screens and the server's screens are the same components; this is the seam
/// where the server's answer becomes a document. `title` is the browser tab's name, `inner`
/// the component's HTML, and the envelope is [`page`] either way.
#[cfg(test)]
pub fn page_of(
    assets: &Assets,
    acct: &str,
    staff: bool,
    path: &str,
    title: &str,
    inner: &str,
    island: Option<String>,
) -> String {
    page_of_with_style(
        assets,
        &Reader::of_handle(acct),
        staff,
        path,
        title,
        inner,
        island,
        None,
    )
}

/// Paints a page component tree alongside the active account's `SessionStyle`.
#[expect(
    clippy::too_many_arguments,
    reason = "document envelope takes asset manifest, session state, route metadata, and style"
)]
pub fn page_of_with_style(
    assets: &Assets,
    reader: &Reader,
    staff: bool,
    path: &str,
    title: &str,
    inner: &str,
    island: Option<String>,
    style: Option<&nodus_ui::session_style::SessionStyle>,
) -> String {
    page_of_with_style_preloads(
        assets,
        reader,
        staff,
        path,
        title,
        inner,
        island,
        style,
        &[],
    )
}

/// Same as [`page_of_with_style`], emitting `<link rel="preload" as="image">` tags for
/// critical above-the-fold images (e.g. a profile's banner and avatar).
#[expect(
    clippy::too_many_arguments,
    reason = "document envelope takes asset manifest, session state, route metadata, style, and preloads"
)]
pub fn page_of_with_style_preloads(
    assets: &Assets,
    reader: &Reader,
    staff: bool,
    path: &str,
    title: &str,
    inner: &str,
    island: Option<String>,
    style: Option<&nodus_ui::session_style::SessionStyle>,
    image_preloads: &[String],
) -> String {
    // The island is the document's one copy of the capability answer: the screens gate on
    // it and the client adopts it, so the first render needs no probe.
    let island = island.map(|json| with_capabilities(json, &reader.host));
    page_marked(
        assets,
        &format!("{title} · {}", reader.acct),
        &chrome_with_style(true, staff, path, inner, style, Some(reader)),
        island.as_deref(),
        style,
        false,
        None,
        false,
        None,
        image_preloads,
    )
}

/// A signed-in page whose body is already the shell's own tree.
///
/// Unlike [`page_of_with_style`] this does not wrap the body in the hand-painted `Frame`:
/// the caller rendered [`nodus_shell::ShellPage`], so the string *is* the tree the browser
/// will adopt. The seed the tree was built from goes into `#nodus-shell`, which is what lets
/// the client's first pass start from the same values; `#app` also carries `data-shell` so
/// the client knows which root to hydrate.
#[expect(
    clippy::too_many_arguments,
    reason = "document envelope takes asset manifest, session state, route metadata, and style"
)]
pub fn page_of_shell(
    assets: &Assets,
    reader: &Reader,
    title: &str,
    body: &str,
    island: Option<String>,
    style: Option<&nodus_ui::session_style::SessionStyle>,
    seed: &nodus_shell::ShellSeed,
    hydrated: bool,
) -> String {
    let island = island.map(|json| with_capabilities(json, &reader.host));
    let seed = serde_json::to_string(seed).ok();
    page_marked(
        assets,
        &format!("{title} · {}", reader.acct),
        body,
        island.as_deref(),
        style,
        false,
        seed.as_deref(),
        hydrated,
        None,
        &[],
    )
}

/// A public page: the reader has no account, so the rail shows no signed-in doors.
#[allow(dead_code)]
pub fn page_of_public(
    assets: &Assets,
    path: &str,
    title: &str,
    inner: &str,
    noindex: bool,
) -> String {
    page_of_public_meta(assets, path, title, inner, noindex, None)
}

/// A public page with its own social metadata.
pub fn page_of_public_meta(
    assets: &Assets,
    path: &str,
    title: &str,
    inner: &str,
    noindex: bool,
    meta: Option<&SocialMeta>,
) -> String {
    page_of_public_meta_preloads(assets, path, title, inner, noindex, meta, &[])
}

/// A public page with social metadata and critical above-the-fold image preloads.
pub fn page_of_public_meta_preloads(
    assets: &Assets,
    path: &str,
    title: &str,
    inner: &str,
    noindex: bool,
    meta: Option<&SocialMeta>,
    image_preloads: &[String],
) -> String {
    page_of_public_meta_preloads_island(
        assets,
        path,
        title,
        inner,
        noindex,
        meta,
        image_preloads,
        None,
    )
}

/// A public page with social metadata, image preloads, and an optional `#nodus-page` island.
#[expect(
    clippy::too_many_arguments,
    reason = "public page rendering takes document facts, social metadata, preloads, and seed island"
)]
pub fn page_of_public_meta_preloads_island(
    assets: &Assets,
    path: &str,
    title: &str,
    inner: &str,
    noindex: bool,
    meta: Option<&SocialMeta>,
    image_preloads: &[String],
    island: Option<String>,
) -> String {
    page_marked(
        assets,
        title,
        &chrome(false, false, path, inner),
        island.as_deref(),
        None,
        noindex,
        None,
        false,
        meta,
        image_preloads,
    )
}

/// The signed-out page, and the shell a signed-in reader gets before their data arrives.
pub fn landing(assets: &Assets) -> String {
    let inner = Owner::new().with(|| nodus_pages::pages::landing::LandingPage().to_html());
    page(
        assets,
        "Nodus",
        &chrome(false, false, "/", &inner),
        None,
        false,
    )
}

/// The shell for every route the client owns.
///
/// The home timeline cannot be painted for a screen the server does not implement (a
/// thread, a profile, the settings pages), so those routes get the chrome: the wordmark,
/// the navigation, and the note that says what is being opened. The client replaces the
/// body the moment it boots, and its store answers the screen from cache when it can.
/// Painting the chrome is still worth it — the reader sees the application, not a blank
/// document, while two megabytes of wasm arrive.
pub fn shell(assets: &Assets, acct: Option<&str>, staff: bool, path: &str) -> String {
    shell_with_style(
        assets,
        acct.map(Reader::of_handle).as_ref(),
        staff,
        path,
        None,
    )
}

pub fn shell_with_style(
    assets: &Assets,
    reader: Option<&Reader>,
    staff: bool,
    path: &str,
    style: Option<&nodus_ui::session_style::SessionStyle>,
) -> String {
    use leptos::prelude::*;

    let Some(reader) = reader else {
        // The client's gate, painted: a signed-out reader gets the form the client mounts,
        // with every verb absent until wasm arrives.
        let inner = Owner::new().with(|| {
            nodus_pages::pages::sign_in::SignInPage(nodus_pages::pages::sign_in::SignInPageProps {
                note: None,
                host: Signal::derive(String::new),
                token: Signal::derive(String::new),
                authorizing: Signal::derive(|| false),
                pasting: Signal::derive(|| false),
                authorize_error: Signal::derive(|| None),
                token_error: Signal::derive(|| None),
                startup_error: Signal::derive(|| None),
                on_host: None,
                on_token: None,
                on_authorize: None,
                on_token_submit: None,
                auth_user: None,
                local_host: None,
                on_continue_auth: None,
                on_switch_auth: None,
            })
            .to_html()
        });
        let meta = public_link_fallback_meta(path);
        let title = meta
            .as_ref()
            .and_then(|meta| meta.title.as_deref())
            .unwrap_or("Sign in · Nodus");
        return page_marked(
            assets,
            title,
            &chrome(false, false, path, &inner),
            None,
            None,
            false,
            None,
            false,
            meta.as_ref(),
            &[],
        );
    };

    crate::pages::render_unclaimed_with_style(assets, reader, staff, path, style)
}

/// The social-card fallback for a shared post or profile link whose live read failed.
///
/// A Telegram or chat unfurler still gets a titled Nodus card pointing at the canonical
/// address instead of a blank preview when the backend cannot resolve the remote object.
fn public_link_fallback_meta(path: &str) -> Option<SocialMeta> {
    public_link_fallback_meta_for(path, instance_host().as_deref())
}

fn public_link_fallback_meta_for(path: &str, web_host: Option<&str>) -> Option<SocialMeta> {
    use nodus_web::shared::router::Route;

    let route = Route::from_path(path);
    let (title, description, kind) = match &route {
        Route::Thread { host, id } if !id.trim().is_empty() => (
            if host.trim().is_empty() {
                "Post on Nodus".to_owned()
            } else {
                format!("Post from {} on Nodus", host.trim())
            },
            "View this post on Nodus.".to_owned(),
            "article",
        ),
        Route::Account(rest) | Route::AccountTab { id: rest, .. } => {
            let (host, segment) = match rest.split_once('/') {
                Some((host, segment)) => (host.trim(), segment.trim()),
                None => ("", rest.trim()),
            };
            let title = if segment.is_empty()
                || host.is_empty()
                || crate::public_api::looks_like_id(segment)
            {
                "Profile on Nodus".to_owned()
            } else {
                format!("@{segment}@{host}")
            };
            (title, "View this profile on Nodus.".to_owned(), "profile")
        }
        _ => return None,
    };
    let url =
        web_host.map(|host| format!("https://{}{}", host.trim_end_matches('/'), route.path()));
    Some(SocialMeta {
        title: Some(title),
        description,
        images: Vec::new(),
        url,
        kind,
        discord_component: None,
    })
}

#[cfg(test)]
pub fn error(assets: &Assets, staff: bool, message: &str) -> String {
    error_with_style(assets, None, staff, message, None)
}

pub fn error_with_style(
    assets: &Assets,
    reader: Option<&Reader>,
    staff: bool,
    message: &str,
    style: Option<&nodus_ui::session_style::SessionStyle>,
) -> String {
    let inner = Owner::new().with(|| {
        nodus_pages::pages::shell::TimelineError(nodus_pages::pages::shell::TimelineErrorProps {
            message: message.to_owned(),
        })
        .to_html()
    });
    let island = reader.and_then(|reader| capability_seed(&reader.host));
    page_with_style(
        assets,
        "Timeline unavailable",
        &chrome_with_style(true, staff, "/home", &inner, style, reader),
        island.as_deref(),
        style,
        false,
    )
}

/// The shell both pages share: the app's stylesheet, its bundle, and the island.
fn page(assets: &Assets, title: &str, body: &str, island: Option<&str>, noindex: bool) -> String {
    page_with_style(assets, title, body, island, None, noindex)
}

/// Whether this document claims to be a Leptos tree the client may adopt.
///
/// `data-hydrate` is a promise: `#app`'s children are the node sequence the client's own
/// view renders, including Leptos' branch markers (`<!--bo-…-->` / `<!--bc-…-->`) and its
/// empty-view placeholders. Only `leptos::ssr::render_to_string` of that exact tree keeps
/// the promise; the hand-painted shell below does not, because it writes `inner_html` blobs
/// and plain markup. The switch exists so a spike can measure the failure; a deploy only
/// sets it once the paint comes from that render.
/// The two attributes `#app` may carry, and the reason they are decided together.
///
/// `data-hydrate` is a promise about `#app`'s CHILDREN: that they are the node sequence the
/// client's own view renders. So it follows the body that produced them (`shell`), not the
/// environment switch — a hand-painted document under the same switch keeps it off, because
/// the client would otherwise walk markup no Leptos tree ever rendered and fail to adopt a
/// page that used to work. `data-shell` names the root the seed belongs to, so it can only
/// appear beside `data-hydrate`.
///
/// Pure on purpose: the switch is read at the call site, so this can be tested without
/// mutating the process environment.
fn hydration_attributes(from_shell: bool, gated: bool) -> (&'static str, &'static str) {
    match (from_shell, gated) {
        (true, true) => (" data-hydrate", " data-shell"),
        _ => ("", ""),
    }
}

/// Whether this process is allowed to let a document claim its body for adoption.
///
/// Read once at the request boundary, then passed to the paint, so the switch cannot be
/// observed halfway through a render and a render test can ask for either answer.
pub(crate) fn hydrating() -> bool {
    matches!(std::env::var("NODUS_TRY_HYDRATE"), Ok(value) if value.trim() == "1")
}

fn page_with_style(
    assets: &Assets,
    title: &str,
    body: &str,
    island: Option<&str>,
    style: Option<&nodus_ui::session_style::SessionStyle>,
    noindex: bool,
) -> String {
    page_marked(
        assets,
        title,
        body,
        island,
        style,
        noindex,
        None,
        false,
        None,
        &[],
    )
}

/// The Open Graph, Twitter card and standard description/canonical tags for a page.
///
/// `meta` carries what a public page knows about its subject; a page without one still
/// advertises the site's own title and description so a pasted link is never blank.
fn social_meta_html(title: &str, meta: Option<&SocialMeta>) -> String {
    let description = meta
        .map(|meta| meta.description.trim())
        .filter(|text| !text.is_empty())
        .unwrap_or(DEFAULT_DESCRIPTION);
    let headline = meta
        .and_then(|meta| meta.title.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(title);
    let object_type = meta.map_or("website", |meta| meta.kind);
    let mut out = format!(
        "<meta name=\"description\" content=\"{description}\">\
         <meta property=\"og:site_name\" content=\"Nodus\">\
         <meta property=\"og:type\" content=\"{object_type}\">\
         <meta property=\"og:title\" content=\"{headline}\">\
         <meta property=\"og:description\" content=\"{description}\">\
         <meta name=\"twitter:title\" content=\"{headline}\">\
         <meta name=\"twitter:description\" content=\"{description}\">",
        description = escape(description),
        object_type = escape(object_type),
        headline = escape(headline),
    );
    let images: Vec<&str> = meta
        .map(|meta| {
            meta.images
                .iter()
                .map(String::as_str)
                .map(str::trim)
                .filter(|url| !url.is_empty())
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    if let Some(first) = images.first() {
        out.push_str(&format!(
            "<meta name=\"twitter:image\" content=\"{first}\">\
             <meta name=\"twitter:card\" content=\"summary_large_image\">",
            first = escape(first),
        ));
        for image in images {
            out.push_str(&format!(
                "<meta property=\"og:image\" content=\"{image}\">",
                image = escape(image),
            ));
        }
    } else {
        out.push_str("<meta name=\"twitter:card\" content=\"summary\">");
    }
    if let Some(component) = meta.and_then(|meta| meta.discord_component.as_deref()) {
        // Discord caps the payload at 3,000 bytes; a payload that would not fit is
        // dropped so the Open Graph fallback answers instead of a broken embed.
        if component.len() <= 3000 {
            out.push_str(&format!(
                "<script id=\"discord:component-embed\" type=\"application/json\">{}</script>",
                component.replace("</", "<\\/"),
            ));
        }
    }
    if let Some(url) = meta
        .and_then(|meta| meta.url.as_deref())
        .map(str::trim)
        .filter(|url| !url.is_empty())
    {
        out.push_str(&format!(
            "<meta property=\"og:url\" content=\"{url}\">\
             <link rel=\"canonical\" href=\"{url}\">",
            url = escape(url),
        ));
    }
    out
}

/// The document envelope. `shell` is the shell seed when the body is a shell tree: it emits
/// `#nodus-shell` and marks `#app` so the client hydrates the root the body came from.
#[expect(
    clippy::too_many_arguments,
    reason = "the envelope takes the manifest, the document strings, and the two islands"
)]
fn page_marked(
    assets: &Assets,
    title: &str,
    body: &str,
    island: Option<&str>,
    style: Option<&nodus_ui::session_style::SessionStyle>,
    noindex: bool,
    shell: Option<&str>,
    hydrated: bool,
    meta: Option<&SocialMeta>,
    image_preloads: &[String],
) -> String {
    let stylesheet = match (&assets.stylesheet_css, &assets.stylesheet) {
        (Some(css), _) => format!("<style>{}</style>", css.replace("</style", "<\\/style")),
        (None, Some(href)) => format!("<link rel=\"stylesheet\" href=\"{}\">", escape(href)),
        (None, None) => String::new(),
    };
    let island = island
        .map(|json| {
            format!(
                "<script id=\"nodus-page\" type=\"application/json\">{}</script>",
                json.replace("</", "<\\/")
            )
        })
        .unwrap_or_default();
    let shell_island = shell
        .map(|json| {
            format!(
                "<script id=\"nodus-shell\" type=\"application/json\">{}</script>",
                json.replace("</", "<\\/")
            )
        })
        .unwrap_or_default();
    let style_island = style
        .map(|s| {
            format!(
                "<script id=\"nodus-session-style\" type=\"application/json\">{}</script>",
                s.to_safe_json_island()
            )
        })
        .unwrap_or_default();
    // The module is discovered only after the document is parsed, and the wasm only after
    // the module runs, so without these the 1.8 MB wasm fetch waits for the JS round trip.
    // The body's inline module still imports the same two hashed files; these links just
    // let the browser start both fetches while the parser is still in the head.
    let mut preload = format!(
        "<link rel=\"modulepreload\" href=\"{script}\">\
         <link rel=\"preload\" as=\"fetch\" crossorigin href=\"{wasm}\">",
        script = escape(&assets.script),
        wasm = escape(&assets.wasm),
    );
    for img in image_preloads
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        preload.push_str(&format!(
            "<link rel=\"preload\" as=\"image\" href=\"{}\">",
            escape(img)
        ));
    }
    let meta_html = social_meta_html(title, meta);
    format!(
        "<!doctype html>\
         <html lang=\"en\" data-theme=\"light\">\
           <head>\
             <meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
             {instance}\
             <link rel=\"icon\" href=\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='8' fill='%230f172a'/%3E%3Ctext x='16' y='23' font-family='system-ui' font-size='20' font-weight='700' text-anchor='middle' fill='%23fff'%3En%3C/text%3E%3C/svg%3E\">\
             <title>{title}</title>\
             {meta_html}\
             {robots}\
             <script>(function(){{var d=window.matchMedia&&window.matchMedia('(prefers-color-scheme: dark)').matches;document.documentElement.dataset.theme=d?'dark':'light';}})()</script>\
             {stylesheet}\
             {preload}\
             <script type=\"module\">\
               import init, * as bindings from '{script}';\
               await init({{ module_or_path: '{wasm}' }});\
               window.wasmBindings = bindings;\
             </script>\
           </head>\
           <body class=\"min-h-screen bg-base-200\">\
             <div id=\"app\"{hydrate}{shell_marker}>{body}</div>\
             {island}\
             {shell_island}\
             {style_island}\
           </body>\
         </html>",
        title = escape(title),
        instance = instance_meta(),
        robots = if noindex {
            "<meta name=\"robots\" content=\"noindex, nofollow\">"
        } else {
            ""
        },
        script = escape(&assets.script),
        wasm = escape(&assets.wasm),
        preload = preload,
        hydrate = hydration_attributes(shell.is_some(), hydrated).0,
        shell_marker = hydration_attributes(shell.is_some(), hydrated).1,
        shell_island = shell_island,
    )
}

#[cfg(test)]
mod tests {
    /// The marker is a promise about `#app`'s children, so a body the shell did not render
    /// never claims it — even when the switch that turns hydration on is set.
    #[test]
    fn a_hand_painted_document_never_claims_hydration() {
        assert_eq!(hydration_attributes(false, true), ("", ""));
        assert_eq!(hydration_attributes(false, false), ("", ""));
        // And the shell body only claims it when the switch allows hydration at all.
        assert_eq!(hydration_attributes(true, false), ("", ""));
        assert_eq!(
            hydration_attributes(true, true),
            (" data-hydrate", " data-shell")
        );
    }

    /// The switch is the only thing that lets a shell paint be adopted, so `/home` must
    /// carry the markers under it and none without it — the hand paint the ordinary
    /// request gets is a different tree, and claiming hydration for it would make the
    /// browser walk nodes the server never drew.
    #[test]
    fn the_home_shell_claims_hydration_only_when_the_switch_allows_it() {
        let reader = Reader {
            host: "misskey.test".to_owned(),
            account_id: "9".to_owned(),
            acct: "ada@misskey.test".to_owned(),
            display_name: "Ada".to_owned(),
            avatar: "https://cdn.test/ada.png".to_owned(),
        };
        let plain = home_with_style(&test_assets(), &reader, false, &[], None, None, false);
        assert!(!plain.contains("data-hydrate"), "{plain}");
        assert!(!plain.contains("data-shell"), "{plain}");
        assert!(!plain.contains("id=\"nodus-shell\""), "{plain}");

        let marked = home_with_style(&test_assets(), &reader, false, &[], None, None, true);
        assert!(
            marked.contains("id=\"app\" data-hydrate data-shell"),
            "{marked}"
        );
        assert!(marked.contains("id=\"nodus-shell\""), "{marked}");
        assert!(marked.contains("\"path\":\"/home\""), "{marked}");
    }

    /// Local and Federated are the same client screen as Home, so their shell paint must be
    /// adoptable on the same terms: the markers, the island's own `which`, the seed's own
    /// address, the composer's tabs with the right one active, and the client's status-card
    /// verbs. A paint that disagrees is the hydration panic, or a hole where the tab strip
    /// was.
    #[test]
    fn local_and_federated_shells_claim_hydration_for_their_own_screen() {
        let reader = Reader {
            host: "misskey.test".to_owned(),
            account_id: "9".to_owned(),
            acct: "ada@misskey.test".to_owned(),
            display_name: "Ada".to_owned(),
            avatar: "https://cdn.test/ada.png".to_owned(),
        };
        let statuses = [status_by(
            "ada@misskey.test",
            "Ada",
            "<p>from the local timeline</p>",
        )];
        for (which, title, path) in [
            ("local", "Local", "/home/local"),
            ("federated", "Federated", "/home/federated"),
        ] {
            let plain = feed_page_with_style(
                &test_assets(),
                &reader,
                false,
                which,
                title,
                path,
                &statuses,
                None,
                None,
                false,
            );
            assert!(!plain.contains("data-hydrate"), "{path}: {plain}");
            assert!(!plain.contains("data-shell"), "{path}: {plain}");
            assert!(!plain.contains("id=\"nodus-shell\""), "{path}: {plain}");

            let marked = feed_page_with_style(
                &test_assets(),
                &reader,
                false,
                which,
                title,
                path,
                &statuses,
                None,
                None,
                true,
            );
            assert!(
                marked.contains("id=\"app\" data-hydrate data-shell"),
                "{path}: {marked}"
            );
            assert!(
                marked.contains(&format!("\"path\":\"{path}\"")),
                "the seed names another address for {path}: {marked}"
            );
            assert!(
                marked.contains(&format!("\"which\":\"{which}\"")),
                "the island names another timeline for {path}: {marked}"
            );
            // The header is the client's own timeline header, not the hand-painted one.
            assert!(
                marked.contains("id=\"nodus-composer-body\""),
                "{path} has no composer body: {marked}"
            );
            // `rows::status_card_view` answers the verbs; the paint must carry them.
            assert!(
                marked.contains("aria-label=\"Reply to this post\""),
                "{path} has no reply verb: {marked}"
            );
            assert!(
                marked.contains("title=\"Add to favourites\""),
                "{path} has no favourite verb: {marked}"
            );
            assert!(
                marked.contains("from the local timeline"),
                "{path} did not paint its statuses: {marked}"
            );
            // One tab strip, and the tab for this address is the active one.
            assert_eq!(
                marked.matches("tab-active").count(),
                1,
                "{path} marks more than one tab: {marked}"
            );
            assert!(
                anchor_for(&marked, path).contains("tab-active"),
                "{path} is not the active tab: {marked}"
            );
        }
    }

    /// The opening `<a …>` tag whose `href` is `href`, for asserting what a link carries.
    fn anchor_for<'a>(html: &'a str, href: &str) -> &'a str {
        let needle = format!("href=\"{href}\"");
        let at = html
            .find(&needle)
            .unwrap_or_else(|| panic!("no link to {href}"));
        let start = html[..at].rfind("<a").expect("anchor start");
        let end = html[at..].find('>').expect("anchor end") + at;
        &html[start..=end]
    }

    use nodus_client_core::model::{Account, CustomEmoji, Status, Visibility};

    use super::*;

    fn test_assets() -> Assets {
        Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        }
    }

    /// A temporary `dist` holding `files`, removed with the test.
    struct BundleDir(std::path::PathBuf);

    impl BundleDir {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let path = std::env::temp_dir()
                .join(format!("nodus-web-server-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("temp bundle dir");
            for (file, contents) in files {
                std::fs::write(path.join(file), contents).expect("temp bundle file");
            }
            Self(path)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for BundleDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Discovered names carry the leading `/` the document serves them at, so `stale` must
    /// resolve them under `dist`. Joining a rooted path replaced `dist`, which pointed the
    /// check at the filesystem root and made every SSR request rescan the bundle and reload
    /// the CSS under the write lock.
    #[test]
    fn a_discovered_bundle_is_not_stale_under_its_dist_directory() {
        let bundle = BundleDir::new(
            "fresh-bundle",
            &[
                ("nodus-web-abc123.js", "export {};"),
                ("nodus-web-abc123_bg.wasm", "\0asm"),
                ("tailwind-abc123.css", "body{}"),
            ],
        );
        let assets = Assets::discover(bundle.path());
        assert_eq!(assets.script, "/nodus-web-abc123.js");
        assert_eq!(assets.wasm, "/nodus-web-abc123_bg.wasm");
        assert_eq!(assets.stylesheet.as_deref(), Some("/tailwind-abc123.css"));
        assert_eq!(assets.stylesheet_css.as_deref(), Some("body{}"));
        assert!(!assets.stale(bundle.path()));
    }

    /// Fixing the leading-slash join must not blind the check: a bundle whose wasm a deploy
    /// removed is still stale, so the host rediscovers the new names.
    #[test]
    fn a_bundle_is_stale_once_an_asset_leaves_dist() {
        let bundle = BundleDir::new(
            "removed-wasm",
            &[
                ("nodus-web-abc123.js", "export {};"),
                ("nodus-web-abc123_bg.wasm", "\0asm"),
                ("tailwind-abc123.css", "body{}"),
            ],
        );
        let assets = Assets::discover(bundle.path());
        assert!(!assets.stale(bundle.path()));
        std::fs::remove_file(bundle.path().join("nodus-web-abc123_bg.wasm")).expect("remove wasm");
        assert!(assets.stale(bundle.path()));
    }

    /// The stylesheet is the only file a CSS-only deploy replaces, so its own removal has to
    /// mark the inline copy stale too.
    #[test]
    fn a_bundle_is_stale_once_its_stylesheet_leaves_dist() {
        let bundle = BundleDir::new(
            "removed-css",
            &[
                ("nodus-web-abc123.js", "export {};"),
                ("nodus-web-abc123_bg.wasm", "\0asm"),
                ("tailwind-abc123.css", "body{}"),
            ],
        );
        let assets = Assets::discover(bundle.path());
        assert!(!assets.stale(bundle.path()));
        std::fs::remove_file(bundle.path().join("tailwind-abc123.css")).expect("remove css");
        assert!(assets.stale(bundle.path()));
    }

    #[test]
    fn the_head_preloads_the_hashed_module_and_wasm() {
        // Without these the wasm request cannot start until the module script has been
        // fetched and run: the served document is the only place that knows both hashes.
        let mut assets = test_assets();
        assets.script = "/nodus-web-abc123.js".to_owned();
        assets.wasm = "/nodus-web-abc123_bg.wasm".to_owned();
        let html = home(&assets, "me@example.org", false, &[], None);
        assert!(
            html.contains("<link rel=\"modulepreload\" href=\"/nodus-web-abc123.js\">"),
            "{html}"
        );
        assert!(
            html.contains(
                "<link rel=\"preload\" as=\"fetch\" crossorigin \
                 href=\"/nodus-web-abc123_bg.wasm\">"
            ),
            "{html}"
        );
        // Both must be in the head, before the module that imports them.
        let head_end = html.find("</head>").expect("head closes");
        let module_start = html
            .find("<script type=\"module\">")
            .expect("module script");
        let preload_start = html.find("rel=\"modulepreload\"").expect("preload");
        assert!(preload_start < module_start && module_start < head_end);
    }

    #[test]
    fn the_island_carries_the_capability_list_under_capabilities() {
        // The browser gates its surfaces on the same list the server painted with, so the
        // first render needs no probe. The key is the contract: `capabilities`, holding the
        // serialized answer with `features` as the published names.
        let host = "capability-island.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::from_parts(
                "0.1.0",
                &[
                    "admin".to_owned(),
                    "moderation".to_owned(),
                    "lists".to_owned(),
                    "pages".to_owned(),
                ],
            ),
        );
        let html = home(&test_assets(), &format!("me@{host}"), false, &[], None);
        let (_, after_open) = html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("island script present");
        let (island_json, _) = after_open.split_once("</script>").expect("closing script");
        let island: serde_json::Value =
            serde_json::from_str(island_json).expect("island is valid JSON");
        let carried = island["capabilities"]["features"]
            .as_array()
            .expect("the island names the capabilities under `capabilities.features`");
        let names: Vec<&str> = carried.iter().filter_map(|name| name.as_str()).collect();
        for name in ["admin", "moderation", "lists", "pages"] {
            assert!(
                names.contains(&name),
                "island is missing {name}: {island_json}"
            );
        }
        // The client parses this exact value into its typed answer; if that stops working
        // the island is decorative and the browser falls back to a probe.
        let adopted: nodus_ui::capabilities::Capabilities =
            serde_json::from_value(island["capabilities"].clone())
                .expect("the client can adopt the island's answer");
        assert!(adopted.supports(nodus_ui::capabilities::Feature::Admin));
    }

    #[test]
    fn feed_sanitizes_nodus_page_island_and_prevents_emoji_breakout() {
        let assets = test_assets();
        let status = Status {
            id: "1".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            content: "<p>hi :wave: <a href=\"https://example.com/:wave:\">link</a></p>\
                      <img src=x onerror=\"fetch('https://attacker.tld')\">"
                .to_owned(),
            visibility: Visibility::Public,
            account: Account {
                id: "1".to_owned(),
                acct: "alice@example.org".to_owned(),
                display_name: "Alice".to_owned(),
                note: "<p>bio</p><script>steal()</script>".to_owned(),
                avatar: String::new(),
                avatar_meta: None,
                created_at: None,
                language: None,
                location: None,
                birthday: None,
                avatar_blurhash: None,
                banner_blurhash: None,
                header: String::new(),
                header_meta: None,
                bot: false,
                locked: false,
                followers_count: 0,
                following_count: 0,
                statuses_count: 0,
                last_status_at: None,
                fields: Vec::new(),
                discoverable: None,
                indexable: None,
                noindex: None,
                also_known_as: Vec::new(),
                moved_to: None,
                emojis: Vec::new(),
                roles: Vec::new(),
                avatar_decorations: Vec::new(),
                is_cat: false,
                online_status: None,
                followers_visibility: None,
                following_visibility: None,
            },
            favourites_count: 0,
            reblogs_count: 0,
            replies_count: 0,
            favourited: false,
            reblogged: false,
            bookmarked: false,
            reblog: None,
            quote: None,
            in_reply_to_id: None,
            group_id: None,
            emojis: vec![CustomEmoji {
                shortcode: "wave".to_owned(),
                url: "https://cdn.test/wave.png".to_owned(),
                static_url: None,
            }],
            url: None,
            sensitive: false,
            spoiler_text: String::new(),
            language: None,
            content_format: None,
            content_source: None,
            media_attachments: Vec::new(),
            mentions: Vec::new(),
            tags: Vec::new(),
            poll: None,
            edited_at: None,
            pinned: None,
            card: None,
            reactions: Vec::new(),
            viewer_reaction: None,
            place: None,
            event: None,
        };

        let html = feed(
            &assets,
            "me@example.org",
            false,
            "home",
            "Home",
            "/home",
            &[status],
            None,
        );
        let (_, after_open) = html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("island script present");
        let (island_json, _) = after_open.split_once("</script>").expect("closing script");

        assert!(!island_json.contains("onerror"), "{island_json}");
        assert!(!island_json.contains("attacker.tld"), "{island_json}");
        assert!(!island_json.contains("<script"), "{island_json}");
        assert!(!island_json.contains("steal()"), "{island_json}");
        assert!(
            html.contains("href=\"https://example.com/:wave:\""),
            "{html}"
        );
    }

    /// A status body is block markup: the sanitiser hands back `<p>` paragraphs. Painted
    /// inside a `<p>` the parser closes that paragraph at the first block child, hoists the
    /// content beside the span, and a hydrating client that walks the body then looks for the
    /// next branch marker next to the hoisted node and panics. The painted document must
    /// therefore be the tree the client builds.
    #[test]
    fn a_painted_card_nests_its_body_outside_a_paragraph() {
        let status = status_by("ada@example.org", "Ada", "<p>one</p><p>two</p>");
        let html = crate::rows::status_card(&status);

        assert!(
            html.contains(
                "class=\"nodus-status-body whitespace-pre-line text-sm leading-relaxed\"><span><p>one</p><p>two</p>"
            ),
            "{html}"
        );
        assert!(!html.contains("<p class=\"whitespace-pre-line"), "{html}");
    }

    #[test]
    fn status_rows_paint_the_preview_card_and_forwarded_reactions_on_both_ssr_paths() {
        let mut status = status_by("ada@example.org", "Ada", "<p>one</p>");
        status.card = Some(nodus_client_core::model::PreviewCard {
            url: "https://example.test/article".to_owned(),
            title: "A page".to_owned(),
            description: "Page description".to_owned(),
            card_type: "link".to_owned(),
            kind: nodus_client_core::model::PreviewCardKind::Link,
            ..nodus_client_core::model::PreviewCard::default()
        });
        status.reactions = vec![nodus_client_core::model::ReactionCount {
            reaction: "👍".to_owned(),
            count: 4,
        }];

        let plain = crate::rows::status_card(&status);
        let public = crate::rows::status_card_public(
            &status,
            "example.org",
            nodus_ui::media_grid::GalleryMode::Compact,
        );
        let hydrated = Owner::new().with(|| {
            crate::rows::status_card_view(
                &status,
                Some("9"),
                nodus_ui::media_grid::GalleryMode::Compact,
            )
            .to_html()
        });
        for html in [&plain, &public, &hydrated] {
            assert!(html.contains("data-preview-card"), "{html}");
            assert!(html.contains("A page"), "{html}");
            assert!(
                html.contains("href=\"https://example.test/article\""),
                "{html}"
            );
            assert!(html.contains("aria-label=\"👍 reaction, 4\""), "{html}");
            assert!(html.contains("data-reactions=\"forwarded\""), "{html}");
        }
    }

    /// A boosted card shows the wrapper's boost time on the attribution line while the
    /// header keeps the boosted post's own age on every SSR card path.
    #[test]
    fn a_boosted_server_card_shows_the_boost_age_and_the_original_age() {
        let mut inner = status_by("bob@remote.example", "Bob", "<p>original</p>");
        inner.created_at = "2026-01-01T00:00:00Z".to_owned();
        let mut wrapper = status_by("ada@example.org", "Ada", "<p></p>");
        wrapper.created_at = "2026-01-02T00:00:00Z".to_owned();
        wrapper.reblog = Some(Box::new(inner));

        let before = crate::rows::now_millis();
        let plain = crate::rows::status_card(&wrapper);
        let public = crate::rows::status_card_public(
            &wrapper,
            "example.org",
            nodus_ui::media_grid::GalleryMode::Compact,
        );
        let hydrated = Owner::new().with(|| {
            crate::rows::status_card_view(
                &wrapper,
                None,
                nodus_ui::media_grid::GalleryMode::Compact,
            )
            .to_html()
        });
        let after = crate::rows::now_millis();
        let boost_ages = [
            nodus_ui::relative_age("2026-01-02T00:00:00Z", before),
            nodus_ui::relative_age("2026-01-02T00:00:00Z", after),
        ];
        let original_ages = [
            nodus_ui::relative_age("2026-01-01T00:00:00Z", before),
            nodus_ui::relative_age("2026-01-01T00:00:00Z", after),
        ];
        for html in [&plain, &public, &hydrated] {
            assert!(
                boost_ages.iter().any(|age| {
                    html.contains(">@ada@example.org</a>")
                        && html.contains(&format!(" boosted {age}"))
                }),
                "boost line missing its age: {html}"
            );
            assert!(
                original_ages
                    .iter()
                    .any(|age| html.contains(&format!(">{age}</a>"))),
                "header missing the original post age: {html}"
            );
            if let Some(original) = original_ages
                .iter()
                .find(|original| boost_ages.iter().all(|boost| boost != *original))
            {
                assert!(
                    !html.contains(&format!(" boosted {original}")),
                    "the boost line must not show the original post age: {html}"
                );
            }
        }
    }

    /// A server paint has no client press target: the body must stay plain instead of
    /// offering a pointer cursor or a link role that opens nothing.
    #[test]
    fn a_static_card_is_not_a_press_target() {
        let status = status_by("ada@example.org", "Ada", "<p>one</p>");

        for html in [
            crate::rows::status_card(&status),
            crate::rows::status_card_public(
                &status,
                "example.org",
                nodus_ui::media_grid::GalleryMode::Compact,
            ),
            Owner::new().with(|| {
                crate::rows::status_card_view(
                    &status,
                    None,
                    nodus_ui::media_grid::GalleryMode::Compact,
                )
                .to_html()
            }),
        ] {
            assert!(!html.contains("cursor-pointer"), "{html}");
            assert!(!html.contains("role=\"link\""), "{html}");
            assert!(!html.contains("tabindex=\"0\""), "{html}");
            assert!(html.contains("nodus-status-body"), "{html}");
        }
    }

    /// A card in an adopted document must carry the controls the client mounts: the author's
    /// menu on the viewer's own status, and the share button on every card. A card painted
    /// with no viewer stays the plain row, so a document with no wasm to adopt it does not
    /// gain a button that cannot work.
    #[test]
    fn a_hydrated_card_carries_the_client_controls() {
        let status = status_by("ada@example.org", "Ada", "<p>one</p>");
        let mine = Owner::new().with(|| {
            crate::rows::status_card_view(
                &status,
                Some("9"),
                nodus_ui::media_grid::GalleryMode::Compact,
            )
            .to_html()
        });
        assert!(mine.contains("<details class=\"dropdown\">"), "{mine}");
        assert!(mine.contains("aria-label=\"Copy link\""), "{mine}");

        let theirs = Owner::new().with(|| {
            crate::rows::status_card_view(
                &status,
                Some("someone-else"),
                nodus_ui::media_grid::GalleryMode::Compact,
            )
            .to_html()
        });
        assert!(!theirs.contains("<details class=\"dropdown\">"), "{theirs}");
        assert!(theirs.contains("aria-label=\"Copy link\""), "{theirs}");

        let plain = crate::rows::status_card(&status);
        assert!(!plain.contains("<details class=\"dropdown\">"), "{plain}");
        assert!(!plain.contains("aria-label=\"Copy link\""), "{plain}");
        assert!(mine.contains("cursor-pointer"), "{mine}");
        assert!(mine.contains("role=\"link\""), "{mine}");
        assert!(mine.contains("tabindex=\"0\""), "{mine}");
    }

    fn status_by(acct: &str, display_name: &str, content: &str) -> Status {
        Status {
            id: "1".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            content: content.to_owned(),
            visibility: Visibility::Public,
            group_id: None,
            account: Account {
                id: "9".to_owned(),
                acct: acct.to_owned(),
                display_name: display_name.to_owned(),
                note: String::new(),
                avatar: "https://cdn.test/ada.png".to_owned(),
                avatar_meta: None,
                created_at: None,
                language: None,
                location: None,
                birthday: None,
                avatar_blurhash: None,
                banner_blurhash: None,
                header: String::new(),
                header_meta: None,
                bot: false,
                locked: false,
                followers_count: 0,
                following_count: 0,
                statuses_count: 0,
                last_status_at: None,
                fields: Vec::new(),
                discoverable: None,
                indexable: None,
                noindex: None,
                also_known_as: Vec::new(),
                moved_to: None,
                emojis: Vec::new(),
                roles: Vec::new(),
                avatar_decorations: Vec::new(),
                is_cat: false,
                online_status: None,
                followers_visibility: None,
                following_visibility: None,
            },
            favourites_count: 0,
            reblogs_count: 0,
            replies_count: 0,
            favourited: false,
            reblogged: false,
            bookmarked: false,
            reblog: None,
            quote: None,
            in_reply_to_id: None,
            emojis: Vec::new(),
            url: None,
            sensitive: false,
            spoiler_text: String::new(),
            language: None,
            content_format: None,
            content_source: None,
            media_attachments: Vec::new(),
            mentions: Vec::new(),
            tags: Vec::new(),
            poll: None,
            edited_at: None,
            pinned: None,
            card: None,
            reactions: Vec::new(),
            viewer_reaction: None,
            place: None,
            event: None,
        }
    }

    #[test]
    fn signed_in_home_paints_the_readers_timeline_and_card() {
        // One paint, the reader's own: the status the server read through the session's
        // server is in the body, and the chrome is drawn from the same session rather than
        // left blank until wasm fills it.
        let reader = Reader {
            host: "misskey.test".to_owned(),
            account_id: "9".to_owned(),
            acct: "ada@misskey.test".to_owned(),
            display_name: "Ada".to_owned(),
            avatar: "https://cdn.test/ada.png".to_owned(),
        };
        let statuses = [status_by(
            "ada@misskey.test",
            "Ada",
            "<p>first from my own server</p>",
        )];
        let html = home_with_style(&test_assets(), &reader, false, &statuses, None, None, false);

        assert!(html.contains("first from my own server"), "{html}");

        // Everything before `<main` is chrome: the rail card must already be there, drawn
        // from the session, rather than left empty for wasm to fill in.
        let (rail, _) = html.split_once("<main").expect("main");
        assert!(
            rail.contains("Ada"),
            "display name missing from rail: {rail}"
        );
        assert!(
            rail.contains("@ada@misskey.test"),
            "session handle missing from rail: {rail}"
        );
        assert!(
            rail.contains("https://cdn.test/ada.png"),
            "the session's avatar is not in the rail: {rail}"
        );
        assert!(
            rail.contains("href=\"/@ada\""),
            "a bare handle resolves at the session's instance, which owns this account: {rail}"
        );
        assert!(
            !html.contains("/accounts/misskey.test/ada"),
            "the rail card must not link to the canonical profile address: {html}"
        );
        assert!(
            html.contains("@ada@misskey.test"),
            "the rail handle is printed once, qualified: {html}"
        );
        assert!(
            !html.contains("@ada@misskey.test@"),
            "the painted handle doubles the host: {html}"
        );
        assert!(
            html.contains("https://cdn.test/ada.png"),
            "the session's avatar is not painted: {html}"
        );
        // The island carries the reader, so a screen that asks the runtime who is signed
        // in gets the same answer the browser's store would give.
        assert!(html.contains("\"acct\":\"ada@misskey.test\""), "{html}");
    }

    #[test]
    fn home_server_frame_paints_the_composer_body() {
        // The composer is the browser's: the editor is wasm-only and arrives with the
        // client, so the host draws the box it boots into. If that box is missing from the
        // document, the first frame is a stand-in the browser has to replace wholesale.
        let reader = Reader {
            host: "misskey.test".to_owned(),
            account_id: "9".to_owned(),
            acct: "ada@misskey.test".to_owned(),
            display_name: "Ada".to_owned(),
            avatar: "https://cdn.test/ada.png".to_owned(),
        };
        let statuses = [status_by(
            "ada@misskey.test",
            "Ada",
            "<p>first from my own server</p>",
        )];
        let html = home_with_style(&test_assets(), &reader, false, &statuses, None, None, false);

        assert!(
            html.contains("id=\"nodus-composer-body\""),
            "the host does not paint the editor's box: {html}"
        );
        // The same nodes the browser's composer renders around it, so hydration adopts
        // them instead of replacing them: the counter's limit and the post button.
        assert!(html.contains("aria-label=\"Write a post\""), "{html}");
        assert!(
            html.contains("What's on your mind?") || html.contains("Post"),
            "{html}"
        );
    }

    fn has_staff_links(html: &str) -> bool {
        html.contains("href=\"/moderation\"") || html.contains("href=\"/admin\"")
    }

    #[test]
    fn a_painted_page_references_nothing_but_this_origin() {
        // The server paints with the bundle this host serves; a document that named another
        // origin would either fail to boot or boot against someone else's app. The one
        // absolute URL the page may carry is the favicon's inline `data:` SVG, and status
        // bodies are absent here so their (legitimately remote) images cannot mask a leak.
        let html = home(&test_assets(), "me@example.org", false, &[], None);
        let (head, rest) = html.split_once("<body").expect("body");
        for (part, name) in [(head, "head"), (rest, "body")] {
            for attribute in ["src=", "href="] {
                assert!(
                    !part.contains(&format!("{attribute}\"http")),
                    "{name} references another origin: {part}"
                );
                assert!(
                    !part.contains(&format!("{attribute}\"//")),
                    "{name} references a protocol-relative origin: {part}"
                );
            }
        }
        assert!(html.contains("from '/nodus-web.js'"), "{html}");
        assert!(
            html.contains("module_or_path: '/nodus-web_bg.wasm'"),
            "{html}"
        );
    }

    #[test]
    fn the_painted_staff_heading_follows_the_doors_it_names() {
        // The server paint had the same defect the browser did: the staff card was drawn
        // whenever the session held a role, even when the instance served neither staff
        // surface, so the document carried a "Staff" heading with no doors under it. The
        // heading now comes from the same two doors that pick the rows.
        let assets = test_assets();

        let absent_host = "no-staff-surfaces.test";
        crate::capabilities::remember_for_test(
            absent_host,
            nodus_ui::capabilities::Capabilities::from_parts("0.1.0", &["lists".to_owned()]),
        );
        let absent = home(&assets, &format!("mod@{absent_host}"), true, &[], None);
        assert!(!absent.contains("Staff"), "{absent}");
        assert!(!absent.contains("data-nav-rail-doors"), "{absent}");
        assert!(!has_staff_links(&absent), "{absent}");

        let both_host = "staff-surfaces.test";
        crate::capabilities::remember_for_test(
            both_host,
            nodus_ui::capabilities::Capabilities::from_parts(
                "0.1.0",
                &["admin".to_owned(), "moderation".to_owned()],
            ),
        );
        let both = home(&assets, &format!("mod@{both_host}"), true, &[], None);
        assert!(both.contains("Staff"), "{both}");
        assert!(both.contains("data-nav-rail-doors"), "{both}");
        assert!(both.contains("href=\"/moderation\""), "{both}");
        assert!(both.contains("href=\"/admin\""), "{both}");
    }

    #[test]
    fn the_shell_paint_provides_the_same_capability_context_as_the_chrome() {
        // A Mastodon baseline serves Lists and keeps no Libraries. The hand-painted chrome
        // already gated its rail on that answer; the shell paint omitted it from scope and
        // drew every door, so the browser adopted a rail node the island had refused.
        let host = "shell-capabilities-mastodon.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::mastodon(),
        );
        let reader = Reader {
            host: host.to_owned(),
            account_id: "9".to_owned(),
            acct: format!("ada@{host}"),
            display_name: "Ada".to_owned(),
            avatar: String::new(),
        };
        let chrome = home_with_style(&test_assets(), &reader, false, &[], None, None, false);
        let shell = home_with_style(&test_assets(), &reader, false, &[], None, None, true);
        for (name, html) in [("chrome", &chrome), ("shell", &shell)] {
            assert!(
                html.contains("href=\"/lists\""),
                "{name} dropped a served door: {html}"
            );
            assert!(
                !html.contains("href=\"/libraries\""),
                "{name} drew a refused door: {html}"
            );
        }

        // A host with no cached answer still paints permissively, so the assertions above
        // are the capability gate answering rather than the rail never offering Libraries.
        let unknown = Reader::of_handle("ada@no-shell-answer.test");
        let permissive = home_with_style(&test_assets(), &unknown, false, &[], None, None, true);
        assert!(permissive.contains("href=\"/libraries\""), "{permissive}");
    }

    #[test]
    fn the_shell_seed_carries_the_staff_answer_the_paint_used() {
        // The adopted tree is handed `#nodus-shell`, and the door it draws comes from that
        // seed until the browser's own probes answer. So the seed has to carry the same
        // answer the hand-painted chrome applies: the capability row decides whether the
        // surface is served at all, the resolved role decides whether this account sees it.
        use nodus_ui::components::rail::NoticeDoor;

        let host = "seeded-staff.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::from_parts(
                "0.1.0",
                &["admin".to_owned(), "moderation".to_owned()],
            ),
        );
        let reader = Reader::of_handle(&format!("mod@{host}"));

        let (doors, notices) = shell_answers(&reader, true);
        assert!(doors.moderation_door(), "{doors:?}");
        assert!(doors.administration_door(), "{doors:?}");
        assert_eq!(notices, Some(NoticeDoor::Unknown));

        // The role is the account's fact, not the instance's.
        let (without_role, _) = shell_answers(&reader, false);
        assert!(!without_role.drawn(), "{without_role:?}");

        // And a surface the answer omits is not a door, whatever the role says.
        let absent_host = "seeded-no-surfaces.test";
        crate::capabilities::remember_for_test(
            absent_host,
            nodus_ui::capabilities::Capabilities::from_parts("0.1.0", &["lists".to_owned()]),
        );
        let (absent, _) = shell_answers(&Reader::of_handle(&format!("mod@{absent_host}")), true);
        assert!(!absent.drawn(), "{absent:?}");

        // The document is the only channel: whatever the seed holds is what the browser
        // reads back, so the answer has to survive the `#nodus-shell` JSON.
        let seed = nodus_shell::ShellSeed {
            signed_in: true,
            path: "/home".to_owned(),
            staff: doors,
            notices,
            ..nodus_shell::ShellSeed::default()
        };
        let json = serde_json::to_string(&seed).expect("seed");
        let read_back: nodus_shell::ShellSeed = serde_json::from_str(&json).expect("seed");
        assert_eq!(read_back.staff, doors);
        assert_eq!(read_back.notices, notices);
    }

    #[test]
    fn an_eligible_instance_draws_no_door_for_an_account_without_a_role() {
        // The other half of the same rule, on the paint that cannot ask a browser: the
        // instance serving both areas is one fact, and this account's role is another. The
        // flag the caller resolved is negative evidence — no staff role on the account —
        // so the door is not drawn and the heading does not survive it. Fail closed: a door
        // on a guess is a room that answers with a refusal.
        let assets = test_assets();
        let host = "role-absent.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::from_parts(
                "0.1.0",
                &["admin".to_owned(), "moderation".to_owned()],
            ),
        );
        let html = home(&assets, &format!("reader@{host}"), false, &[], None);
        assert!(!html.contains("Staff"), "{html}");
        assert!(!html.contains("data-nav-rail-doors"), "{html}");
        assert!(!has_staff_links(&html), "{html}");
    }

    #[test]
    fn staff_links_follow_explicit_flag_only() {
        let assets = test_assets();

        // Staff renders include moderation and administration links.
        let staff_home = home(&assets, "mod@example.com", true, &[], None);
        assert!(staff_home.contains("href=\"/moderation\""));
        assert!(staff_home.contains("href=\"/admin\""));

        let staff_feed = feed(
            &assets,
            "mod@example.com",
            true,
            "local",
            "Local",
            "/home/local",
            &[],
            None,
        );
        assert!(staff_feed.contains("href=\"/moderation\""));
        assert!(staff_feed.contains("href=\"/admin\""));

        let staff_page = page_of(
            &assets,
            "mod@example.com",
            true,
            "/lists",
            "Lists",
            "<p/>",
            None,
        );
        assert!(staff_page.contains("href=\"/moderation\""));
        assert!(staff_page.contains("href=\"/admin\""));

        let staff_shell = shell(&assets, Some("mod@example.com"), true, "/settings/account");
        assert!(staff_shell.contains("href=\"/moderation\""));
        assert!(staff_shell.contains("href=\"/admin\""));

        let staff_error = error(&assets, true, "unavailable");
        assert!(staff_error.contains("href=\"/moderation\""));
        assert!(staff_error.contains("href=\"/admin\""));

        // Non-staff and public renders immediately after never include staff links.
        assert!(!has_staff_links(&home(
            &assets,
            "user@example.com",
            false,
            &[],
            None
        )));
        assert!(!has_staff_links(&feed(
            &assets,
            "user@example.com",
            false,
            "local",
            "Local",
            "/home/local",
            &[],
            None,
        )));
        assert!(!has_staff_links(&page_of(
            &assets,
            "user@example.com",
            false,
            "/lists",
            "Lists",
            "<p/>",
            None,
        )));
        assert!(!has_staff_links(&shell(
            &assets,
            Some("user@example.com"),
            false,
            "/settings/account",
        )));
        assert!(!has_staff_links(&error(&assets, false, "unavailable")));
        assert!(!has_staff_links(&shell(&assets, None, true, "/sign-in")));
        assert!(!has_staff_links(&landing(&assets)));
        assert!(!has_staff_links(&page_of_public(
            &assets,
            "/status/example.com/1",
            "Post",
            "<p/>",
            false,
        )));
    }

    #[test]
    fn unresolved_shared_links_still_emit_fallback_social_meta() {
        let status = super::public_link_fallback_meta_for(
            "/status/misskey.io/117878123",
            Some("nodus.luxuride.eu"),
        )
        .expect("a shared thread path gets fallback metadata");
        assert_eq!(
            status.title.as_deref(),
            Some("Post from misskey.io on Nodus")
        );
        assert_eq!(
            status.url.as_deref(),
            Some("https://nodus.luxuride.eu/status/misskey.io/117878123")
        );
        assert_eq!(status.kind, "article");

        let profile = super::public_link_fallback_meta_for(
            "/accounts/misskey.io/Colon_BR",
            Some("nodus.luxuride.eu"),
        )
        .expect("a shared profile path gets fallback metadata");
        assert_eq!(profile.title.as_deref(), Some("@Colon_BR@misskey.io"));
        assert_eq!(profile.kind, "profile");
        assert_eq!(
            profile.url.as_deref(),
            Some("https://nodus.luxuride.eu/accounts/misskey.io/Colon_BR")
        );

        assert!(
            super::public_link_fallback_meta_for("/sign-in", Some("nodus.luxuride.eu")).is_none()
        );
    }

    #[test]
    fn the_signed_out_shell_carries_fallback_meta_for_an_unresolved_shared_link() {
        let html = shell(&test_assets(), None, false, "/status/misskey.io/117878123");
        assert!(html.contains("<meta property=\"og:title\""), "{html}");
        assert!(
            html.contains("Post from misskey.io on Nodus"),
            "an unresolved link is still a titled card, not a blank preview: {html}"
        );
        assert!(html.contains("<meta property=\"og:description\""), "{html}");

        let plain = shell(&test_assets(), None, false, "/sign-in");
        assert!(plain.contains("Sign in · Nodus"), "{plain}");
        assert!(!plain.contains("Post from"), "{plain}");
    }
}
