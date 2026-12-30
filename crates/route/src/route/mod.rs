//! What a screen needs from the platform, and the no-op answers the server gives.
//!
//! The renderer asks for one synchronous snapshot per read. The browser answers from the
//! live SDK store; the server answers from the page it prefetched. An operation the server
//! cannot perform is reported as unavailable, so the screen draws its own failure state
//! instead of a second, server-only page.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{
    Account, Context, Conversation, Filter, FollowListQuery, List, Poll, ProfilePostQuery,
    Relationship, Status, Tag,
};
use nodus_shared::{AccountItem, PostItem};
use nodus_state::page::{PageEntry, PageKind};
use nodus_web::shared::pagination::PageMeta;
use nodus_web::shared::router::Route;

use crate::Alive;
use crate::components::CardRenderer;
use crate::pages::settings::nav::SettingsSection;

pub mod live;
pub mod screens;
use screens::account::AccountScreen;
use screens::admin::{AdminScreen, ModerationScreen};
use screens::compose::ComposeScreen;
use screens::directory::DirectoryScreen;
use screens::feed::FeedScreen;
use screens::lists::ListsScreen;
use screens::messages::MessagesScreen;
use screens::notifications::NotificationsScreen;
use screens::people::PeopleList;
use screens::saved::SavedScreen;
use screens::scheduled::ScheduledScreen;
use screens::search::SearchScreen;
use screens::settings::SettingsScreen;
use screens::tag::TagScreen;
use screens::thread::ThreadScreen;

/// Which timeline a route asks for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TimelineKind {
    Home,
    Local,
    Federated,
    Account(String),
    List(String),
    Tag(String),
}

/// One page of a timeline, as the platform can answer it right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimelineReply {
    pub items: Vec<Status>,
    pub cursor: Option<String>,
    pub held: bool,
    pub unavailable: bool,
}

impl TimelineReply {
    /// The answer when the stateless platform has no page for this timeline.
    #[must_use]
    pub fn unavailable() -> Self {
        Self {
            unavailable: true,
            ..Self::default()
        }
    }
}

/// How often an open screen re-reads while background backfill is still pending.
pub const BACKFILL_POLL_MS: u32 = 1_500;

/// Which thread a context slice read addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThreadTarget {
    /// The signed-in reader's own instance, by focal status id.
    Session(String),
    /// A host read anonymously, by host and focal status id.
    Public { host: String, id: String },
}

/// One read of a thread's context: the chain above and one reply window below.
#[derive(Clone, Debug, Default)]
pub struct ThreadSlice {
    /// The statuses above the focal post, oldest first.
    pub ancestors: Vec<Status>,
    /// Replies below the focal post, oldest first within the fetched window.
    pub descendants: Vec<Status>,
    /// The cursor and pending state this read carried.
    pub meta: PageMeta,
}

/// The recommended accounts already in hand.
#[derive(Clone, Debug, Default)]
pub struct FeedPeopleView {
    pub items: Vec<AccountItem>,
    pub degraded: Option<String>,
    pub cursor: Option<String>,
    pub error: Option<String>,
    pub refreshing: bool,
}

/// The recommended posts already in hand.
#[derive(Clone, Debug, Default)]
pub struct FeedPostsView {
    pub items: Vec<PostItem>,
    pub cursor: Option<String>,
    pub error: Option<String>,
    pub refreshing: bool,
}

/// Which half of the feed a load names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeedKind {
    People,
    Posts,
}

/// The signed-in account, as much as a view needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionView {
    pub host: String,
    pub account_id: String,
    pub acct: String,
}

/// A change the reader asked for.
#[derive(Clone, Debug)]
pub enum Action {
    Favourite {
        id: String,
        on: bool,
    },
    Reblog {
        id: String,
        on: bool,
    },
    Bookmark {
        id: String,
        on: bool,
    },
    DeleteStatus(String),
    Vote {
        poll: String,
        choices: Vec<usize>,
    },
    Reply {
        parent: String,
        text: String,
    },
    Follow {
        id: String,
        on: bool,
    },
    Mute {
        id: String,
        on: bool,
    },
    Block {
        id: String,
        on: bool,
    },
    AnswerFollowRequest {
        id: String,
        accept: bool,
    },
    ReadConversation(String),
    MuteConversation {
        id: String,
        on: bool,
    },
    CreateList(String),
    RenameList {
        id: String,
        title: String,
    },
    DeleteList(String),
    SetListMember {
        list: String,
        account: String,
        member: bool,
    },
    DeleteFilter(String),
    FeatureTag(String),
    UnfeatureTag(String),
    CancelScheduled(String),
    OpenMedia {
        urls: Vec<String>,
        index: usize,
    },
    UpdateProfile {
        display_name: String,
        note: String,
    },
}

/// What a completed action answered with, when the screen needs the new value.
#[derive(Clone, Debug)]
pub enum ActionResult {
    None,
    Status(Status),
    Poll(Poll),
    Conversation(Conversation),
    Relationship(Relationship),
    List(List),
    Filter(Filter),
    Account(Account),
}

/// The platform side of a rendered route.
pub trait Runtime: Send + Sync + 'static {
    /// Bumps whenever a store the screen reads has changed.
    fn revision(&self) -> Signal<u64>;

    /// The current snapshot. Called while rendering; must not start work.
    fn timeline(&self, kind: &TimelineKind) -> TimelineReply;

    /// Starts a read and reports completion. The server answers immediately; the browser
    /// spawns it and calls `done` when the store has been updated.
    fn load_timeline(
        &self,
        kind: TimelineKind,
        cursor: Option<String>,
        done: Callback<Result<(), String>>,
    );

    /// One stored page, if the platform can answer it now.
    fn page(&self, _kind: &PageKind) -> Option<PageEntry> {
        None
    }

    /// Starts a page read. `cursor` is the page the reader is continuing from.
    fn load_page(
        &self,
        _kind: PageKind,
        _cursor: Option<String>,
        done: Callback<Result<(), String>>,
    ) {
        done.run(Err("This page is not available without the app.".to_owned()));
    }

    /// Whether a timeline still has background history being filled.
    fn timeline_pending(&self, _kind: &TimelineKind) -> bool {
        false
    }

    /// Watches live status updates on the signed-in reader's stream.
    ///
    /// Returns a callback that unregisters the listener, when the paint has a stream.
    fn watch_status_updates(&self, _on_update: Callback<Status>) -> Option<Callback<()>> {
        None
    }

    /// Subscribes to multiplexed client-sync updates for one topic while a screen is mounted.
    ///
    /// Returns a callback that releases the subscription on cleanup.
    fn watch_topic(&self, _topic: &str) -> Option<Callback<()>> {
        None
    }

    /// Appends one live status to a held timeline, deduped by id.
    fn append_timeline_status(&self, _kind: &TimelineKind, _status: Status) {}

    /// The cursor and pending state a thread read left behind.
    fn thread_meta(&self, _target: &ThreadTarget) -> PageMeta {
        PageMeta::default()
    }

    /// Loads a thread context slice; `cursor` continues with older replies.
    fn load_thread_slice(
        &self,
        _target: ThreadTarget,
        _cursor: Option<String>,
        done: Callback<Result<ThreadSlice, String>>,
    ) {
        done.run(Ok(ThreadSlice::default()));
    }

    /// A status already in hand, if the platform keeps one.
    /// The normal composer, when this paint can write. The server has no client editor, so
    /// its thread keeps the plain reply card.
    fn reply_composer(
        &self,
        _parent: String,
        _replies: RwSignal<Vec<Status>>,
    ) -> Option<ChildrenFn> {
        None
    }

    fn status(&self, _id: &str) -> Option<Status> {
        None
    }

    /// A conversation context already in hand.
    fn context(&self, _id: &str) -> Option<Context> {
        None
    }

    /// An account already in hand.
    fn account(&self, _id: &str) -> Option<Account> {
        None
    }

    /// An account already in hand, matched by handle (`name` at `host`).
    fn account_by_handle(&self, _host: &str, _name: &str) -> Option<Account> {
        None
    }

    /// A public status already in hand, if any.
    fn public_status(&self, _host: &str, _id: &str) -> Option<Status> {
        None
    }

    /// The viewer's relationship to an account.
    fn relationship(&self, _id: &str) -> Option<Relationship> {
        None
    }

    /// Loads one status, then one context.
    fn load_thread(
        &self,
        _id: String,
        _status: Callback<Result<Status, String>>,
        _context: Callback<Result<Context, String>>,
    ) {
    }

    /// The recommended accounts already in hand.
    fn feed_people(&self) -> FeedPeopleView {
        FeedPeopleView::default()
    }

    /// The recommended posts already in hand.
    fn feed_posts(&self) -> FeedPostsView {
        FeedPostsView::default()
    }

    /// Loads one feed page; `None` is the first page or a refresh.
    fn load_feed(
        &self,
        _kind: FeedKind,
        _cursor: Option<String>,
        done: Callback<Result<(), String>>,
    ) {
        done.run(Err("The feed needs the app.".to_owned()));
    }

    /// The client's account row; the server has none because it has no items.
    fn feed_people_row(&self) -> Option<Callback<AccountItem, AnyView>> {
        None
    }

    /// The client's post row; the server has none because it has no items.
    fn feed_posts_row(&self) -> Option<Callback<PostItem, AnyView>> {
        None
    }

    /// Opens the feed settings, a browser route.
    fn feed_settings(&self) -> Option<Callback<()>> {
        None
    }

    /// Loads a post from a host that has no session, for a shared link.
    fn load_public_thread(
        &self,
        _host: String,
        _id: String,
        status: Callback<Result<Status, String>>,
        context: Callback<Result<Context, String>>,
    ) {
        let message = "This post needs a host that can be read.".to_owned();
        status.run(Err(message.clone()));
        context.run(Err(message));
    }

    /// Loads a profile and the relationship that decides its verbs.
    fn load_profile(
        &self,
        _id: String,
        _account: Callback<Result<Account, String>>,
        _relationship: Callback<Result<Option<Relationship>, String>>,
    ) {
    }

    /// Reads an account from a host that has no session.
    fn public_account(&self, _host: &str, _id: &str) -> Option<Account> {
        None
    }

    /// Loads an account from a host that has no session.
    fn load_public_account(
        &self,
        host: String,
        id: String,
        done: Callback<Result<Account, String>>,
    ) {
        let _ = (host, id, done);
    }

    /// The public posts already read for an account with no session.
    fn public_account_statuses(&self, _host: &str, _id: &str) -> Vec<Status> {
        Vec::new()
    }

    /// The cursor and pending state of a public account's posts, when the paint tracks it.
    fn public_account_meta(&self, _host: &str, _id: &str) -> Option<PageMeta> {
        None
    }

    /// Whether an account's public posts have already been read.
    ///
    /// The list alone cannot tell a genuinely empty account from one not read yet, so
    /// this is the separate answer the profile screen waits on instead of reading forever.
    fn public_account_statuses_loaded(&self, host: &str, id: &str) -> bool {
        !self.public_account_statuses(host, id).is_empty()
    }

    /// Loads the public posts of an account with no session.
    fn load_public_account_statuses(
        &self,
        host: String,
        id: String,
        done: Callback<Result<Vec<Status>, String>>,
    ) {
        let _ = (host, id, done);
    }

    /// The public posts already read as pinned for an account with no session.
    fn public_account_pinned_statuses(&self, _host: &str, _id: &str) -> Vec<Status> {
        Vec::new()
    }

    /// Whether an account's public pinned posts have already been read.
    fn public_account_pinned_statuses_loaded(&self, host: &str, id: &str) -> bool {
        !self.public_account_pinned_statuses(host, id).is_empty()
    }

    /// Loads the public pinned posts of an account with no session.
    fn load_public_account_pinned_statuses(
        &self,
        host: String,
        id: String,
        done: Callback<Result<Vec<Status>, String>>,
    ) {
        let _ = (host, id, done);
    }

    /// The public followers already read for an account with no session.
    fn public_account_followers(&self, _host: &str, _id: &str) -> Option<Vec<Account>> {
        None
    }

    /// The pagination cursor for an account's cached public followers.
    fn public_account_followers_cursor(&self, _host: &str, _id: &str) -> Option<String> {
        None
    }

    /// Whether the connected instance natively supports server-side profile post and
    /// follower/following queries (`filter`, `sort`, `q`, `offset`).
    fn server_profile_queries(&self) -> bool {
        false
    }

    /// Loads a filtered/sorted page of a public account's posts (anonymous or cross-host).
    #[expect(
        clippy::type_complexity,
        reason = "trait method carries the paged (items, next_cursor) Callback signature"
    )]
    fn load_public_account_statuses_query(
        &self,
        host: String,
        id: String,
        query: ProfilePostQuery,
        after: Option<String>,
        done: Callback<Result<(Vec<Status>, Option<String>), String>>,
    ) {
        let _ = (host, id, query, after, done);
    }

    /// Loads a filtered/sorted/searched page of a public account's followers or following.
    #[expect(
        clippy::type_complexity,
        reason = "trait method carries the paged (items, next_cursor) Callback signature"
    )]
    fn load_public_account_follow_query(
        &self,
        host: String,
        id: String,
        followers: bool,
        query: FollowListQuery,
        after: Option<String>,
        done: Callback<Result<(Vec<Account>, Option<String>), String>>,
    ) {
        let _ = (host, id, followers, query, after, done);
    }

    /// Loads the public posts older than `max_id`.
    fn load_public_account_statuses_before(
        &self,
        host: String,
        id: String,
        max_id: String,
        done: Callback<Result<Vec<Status>, String>>,
    ) {
        let _ = (host, id, max_id, done);
    }

    /// Loads an account's public followers (first page).
    fn load_public_account_followers(
        &self,
        host: String,
        id: String,
        done: Callback<Result<Vec<Account>, String>>,
    ) {
        let _ = (host, id, done);
    }

    /// Loads a page of an account's public followers, optionally filtered by `q` and paged by `after`.
    #[expect(
        clippy::type_complexity,
        reason = "trait method carries the paged (items, next_cursor) Callback signature"
    )]
    fn load_public_account_followers_page(
        &self,
        host: String,
        id: String,
        after: Option<String>,
        q: Option<String>,
        done: Callback<Result<(Vec<Account>, Option<String>), String>>,
    ) {
        let _ = (host, id, after, q, done);
    }

    /// The public follows already read for an account with no session.
    fn public_account_following(&self, _host: &str, _id: &str) -> Option<Vec<Account>> {
        None
    }

    /// The pagination cursor for an account's cached public following.
    fn public_account_following_cursor(&self, _host: &str, _id: &str) -> Option<String> {
        None
    }

    /// Loads the accounts an account follows publicly (first page).
    fn load_public_account_following(
        &self,
        host: String,
        id: String,
        done: Callback<Result<Vec<Account>, String>>,
    ) {
        let _ = (host, id, done);
    }

    /// Loads a page of the accounts an account follows publicly, optionally filtered by `q` and paged by `after`.
    #[expect(
        clippy::type_complexity,
        reason = "trait method carries the paged (items, next_cursor) Callback signature"
    )]
    fn load_public_account_following_page(
        &self,
        host: String,
        id: String,
        after: Option<String>,
        q: Option<String>,
        done: Callback<Result<(Vec<Account>, Option<String>), String>>,
    ) {
        let _ = (host, id, after, q, done);
    }

    /// Loads viewer relationships for a batch of account ids (signed-in only).
    fn load_relationships(
        &self,
        ids: Vec<String>,
        done: Callback<Result<Vec<Relationship>, String>>,
    ) {
        let _ = (ids, done);
        done.try_run(Ok(Vec::new()));
    }

    /// Notes that a reader opened a public target, so the crawler can follow.
    fn note_browse(
        &self,
        _kind: &'static str,
        _host: String,
        _id: String,
        _acct: Option<String>,
        _url: Option<String>,
    ) {
    }

    /// The instance this deployment belongs to, for unsigned local links.
    fn public_host(&self) -> Option<String> {
        None
    }

    /// The signed-in account, if any.
    fn session(&self) -> Option<SessionView> {
        None
    }

    /// Follow requests waiting for an answer.
    fn follow_requests(&self) -> Option<Vec<Account>> {
        None
    }

    /// Loads the follow-request queue.
    fn load_follow_requests(&self, _done: Callback<Result<Vec<Account>, String>>) {}

    /// The lists the viewer owns.
    fn lists(&self) -> Option<Vec<List>> {
        None
    }

    /// Loads the list collection.
    fn load_lists(&self, _done: Callback<Result<Vec<List>, String>>) {}

    /// The accounts on one list, as last read.
    fn list_accounts(&self, _id: &str) -> Option<Vec<Account>> {
        None
    }

    /// Loads the accounts on one list.
    fn load_list_accounts(&self, _id: String, _done: Callback<Result<Vec<Account>, String>>) {}

    /// Performs one reader action. A stateless paint refuses it.
    /// Search accounts for a list's add form.
    fn search_accounts(&self, _query: String, done: Callback<Result<Vec<Account>, String>>) {
        done.run(Err("Search needs the app.".to_owned()));
    }

    fn action(&self, _action: Action, done: Callback<Result<ActionResult, String>>) {
        done.run(Err(
            "This action is not available without the app.".to_owned()
        ));
    }

    /// The settings sections the browser can build with its own forms.
    fn settings_body(&self, _section: SettingsSection) -> Option<ChildrenFn> {
        None
    }

    /// The instance the reader is signed in on, when they are.
    ///
    /// A stateless paint has no session, which is what decides whether a profile link from
    /// another instance can be resolved to a local account: without one there is nothing to
    /// act with, so the visitor's page is the whole answer.
    fn session_host(&self) -> Option<String> {
        None
    }

    /// Custom visual framing and navigation layout for the active session.
    fn session_style(&self) -> nodus_ui::session_style::SessionStyle {
        nodus_ui::session_style::SessionStyle::default()
    }

    /// Reads the banners an account published for its readers.
    ///
    /// A stateless paint has no transport, so it has no reader and draws no banners; the
    /// browser answers with a request only when the instance advertises `style_public`.
    fn profile_banners(&self) -> Option<nodus_pages::profile::ProfileBanners> {
        None
    }

    /// A route body only the browser can build: the editor, the staff probe.
    fn body(&self, _route: &Route) -> Option<ChildrenFn> {
        None
    }

    /// The clock both paints use for post ages.
    fn now_millis(&self) -> f64;

    /// The query string argument a route was opened with.
    fn query(&self, _key: &str) -> Option<String> {
        None
    }

    /// The screen a More page was opened from, so its own section stays marked.
    fn last_path(&self) -> Option<String> {
        None
    }

    /// A destination click. The server has nowhere to navigate and leaves the default.
    fn drop_account(&self, _kind: &PageKind, _account: &str) {}
    fn navigate(&self, _path: String) {}

    /// One hashtag's header, read with the session.
    ///
    /// `Ok(None)` is an instance whose tag API does not know the name: a 404 there means
    /// the tag does not exist, which the screen shows as a note instead of an error.
    fn load_tag(&self, _name: String, done: Callback<Result<Option<Tag>, String>>) {
        done.run(Err("This tag can only be read in the app.".to_owned()));
    }

    /// Follows or unfollows a tag, answering with the instance's own state.
    ///
    /// The returned tag is what the screen shows: `following` is the server's answer, not
    /// the reader's click. `Ok(None)` is the same absent-tag answer as [`Self::load_tag`].
    fn follow_tag(&self, _name: String, _on: bool, done: Callback<Result<Option<Tag>, String>>) {
        done.run(Err("Following a tag needs the app.".to_owned()));
    }

    /// Whether this paint can follow tags at all, which is what draws the verb.
    fn can_follow_tags(&self) -> bool {
        false
    }

    /// A platform trigger that asks for the next page when it scrolls into view.
    fn infinite_more(&self, _active: Signal<bool>, _on_load: Callback<()>) -> Option<ChildrenFn> {
        None
    }

    /// Runs `f` once after `delay_ms`, when this paint owns a timer.
    ///
    /// The stateless paint has no timer; the screens only schedule work for pending
    /// metadata the live runtime supplies, so the no-op default leaves SSR inert.
    fn after(&self, _delay_ms: u32, _f: Callback<()>) {}
}

/// The callback a stateless paint supplies for one verb: present, but inert.
#[must_use]
pub fn noop<In>() -> Callback<In>
where
    In: Send + Sync + 'static,
{
    Callback::new(|_| ())
}

/// Whether an account address segment is one of our ids rather than a handle.
///
/// Mastodon's ids are digit strings and ours are 26-character ULIDs; a handle is neither,
/// which is what lets a bare name resolve as a name.
#[must_use]
pub fn looks_like_id(segment: &str) -> bool {
    let digits = !segment.is_empty() && segment.chars().all(|c| c.is_ascii_digit());
    let ulid = segment.len() == 26 && segment.chars().all(|c| c.is_ascii_alphanumeric());
    digits || ulid
}

fn render_account_route(
    runtime: Arc<dyn Runtime>,
    id: String,
    tab: nodus_web::shared::router::ProfileTab,
    card: CardRenderer,
) -> AnyView {
    match id.split_once('/') {
        Some((host, id)) if !host.is_empty() && !id.is_empty() => {
            let signed_in = runtime.session_host();
            if signed_in
                .as_ref()
                .is_some_and(|mine| mine.eq_ignore_ascii_case(host))
                && looks_like_id(id)
            {
                view! { <AccountScreen runtime id=id.to_owned() initial_tab=tab card/> }.into_any()
            } else if signed_in.is_some() {
                view! {
                    <crate::route::screens::profile::ProfileScreen
                        runtime
                        host=host.to_owned()
                        name=id.to_owned()
                        initial_tab=tab
                        card
                    />
                }
                .into_any()
            } else {
                view! {
                    <crate::route::screens::public_account::PublicAccountScreen
                        runtime
                        host=host.to_owned()
                        id=id.to_owned()
                        initial_tab=tab
                        card
                    />
                }
                .into_any()
            }
        }
        _ if runtime.session_host().is_some() && !looks_like_id(&id) => {
            let host = runtime.session_host().unwrap_or_default();
            view! {
                <crate::route::screens::profile::ProfileScreen
                    runtime
                    host
                    name=id.clone()
                    initial_tab=tab
                    card
                />
            }
            .into_any()
        }
        _ => view! { <AccountScreen runtime id initial_tab=tab card/> }.into_any(),
    }
}

/// The source instance an address names for an unsigned paint, when it names one.
///
/// A public `/@name@host` or `/@name@host/{id}` page was read from `host`, so a bare
/// account inside it belongs to that instance rather than to this deployment. A signed-in
/// paint's session host takes precedence over this, because a bare handle resolves there.
fn route_source_host(route: &Route) -> Option<String> {
    let host = match route {
        Route::Thread { host, .. } => host.trim(),
        Route::Account(rest) | Route::AccountTab { id: rest, .. } => {
            rest.split_once('/').map_or("", |(host, _)| host.trim())
        }
        _ => "",
    };
    (!host.is_empty()).then(|| host.to_owned())
}

/// The route renderer both paints call.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one arm per route: the match is the router, and splitting it hides a missing screen"
)]
pub fn RouteView(
    runtime: Arc<dyn Runtime>,
    route: Route,
    card: CardRenderer,
    #[prop(optional_no_strip)] header: Option<ChildrenFn>,
    #[prop(optional_no_strip)] banner: Option<ChildrenFn>,
) -> impl IntoView {
    // The one link rule both paints read for every account and status address below. A
    // signed-in paint resolves a bare handle at the session's instance, which is also where
    // its data comes from. An unsigned paint resolves one here, so the route's public host
    // refines the source: a shared `/@name@remote` page was read from `remote`, and its
    // accounts keep that instance in their paths.
    let inherited = nodus_ui::links::hosts();
    let web_host = runtime
        .public_host()
        .or_else(|| inherited.web_host().map(str::to_owned));
    let links = if let Some(session_host) = runtime.session_host() {
        nodus_ui::links::LinkHosts::for_session(web_host.as_deref(), Some(&session_host))
    } else {
        let source_host = route_source_host(&route)
            .or_else(|| inherited.source_host().map(str::to_owned))
            .or_else(|| web_host.clone());
        nodus_ui::links::LinkHosts::new(web_host.as_deref(), source_host.as_deref())
    };
    nodus_ui::links::provide_links(links);

    // A surface this instance does not serve explains itself here, before a screen starts
    // reading something that 404s. `None` (no probe yet, or a stateless paint that carried no
    // list) draws the screen as it always did: the answer is missing, not negative.
    let at = nodus_ui::capabilities::serves();
    let answer = at.get_untracked();
    if let Some(surface) = surface_of(&route)
        && !nodus_ui::capabilities::admits(answer.as_ref(), surface)
    {
        return view! { <nodus_ui::UnsupportedSurface surface=surface/> }.into_any();
    }
    if let Some(body) = runtime.body(&route) {
        return body().into_any();
    }
    match route {
        // The editor's middle is the card tray: the rail and the banners are what is being
        // arranged, so the largest area is the list of what is not on the rail yet. A server
        // render knows no draft, so the tray paints the catalogue with its buttons disabled.
        Route::StyleEditor => view! {
            <nodus_ui::components::sidebar::ModuleTray
                layout=Signal::derive(Vec::new)
                nav=Signal::derive(nodus_ui::session_style::NavLayout::default)
                staff_rail=Signal::derive(|| nodus_ui::session_style::ModuleRail::Left)
                editor=None
            />
        }
        .into_any(),
        // The reader's own page with the arranging tools on: the address says which page,
        // and this says what is painted under the chrome.
        Route::Home | Route::Local | Route::Federated => {
            let kind = match route {
                Route::Local => TimelineKind::Local,
                Route::Federated => TimelineKind::Federated,
                _ => TimelineKind::Home,
            };
            view! {
                <TimelineScreen runtime kind header banner card/>
            }
            .into_any()
        }
        Route::Notifications => view! {
            <NotificationsScreen runtime card/>
        }
        .into_any(),
        Route::Tag(name) => view! {
            <TagScreen runtime name card/>
        }
        .into_any(),
        Route::RemoteTimeline { host, .. } => view! {
            <section class="flex flex-col gap-3">
                <nodus_ui::components::page_header::PageHeader
                    title=host
                    description="Sign in to stream this remote Misskey live timeline."
                />
                <nodus_ui::StatusCardSkeletonList count=4/>
            </section>
        }
        .into_any(),
        Route::Messages => view! {
            <MessagesScreen runtime/>
        }
        .into_any(),
        Route::Saved(shelf) => view! {
            <SavedScreen runtime shelf card/>
        }
        .into_any(),
        Route::Directory => view! {
            <DirectoryScreen runtime/>
        }
        .into_any(),
        Route::Scheduled => view! {
            <ScheduledScreen runtime/>
        }
        .into_any(),
        Route::Search => view! {
            <SearchScreen runtime card/>
        }
        .into_any(),
        Route::Thread { host, id } => view! {
            <ThreadScreen runtime host id card/>
        }
        .into_any(),
        Route::Account(id) => render_account_route(runtime, id, nodus_web::shared::router::ProfileTab::Posts, card),
        Route::AccountTab { id, tab } => render_account_route(runtime, id, tab, card),
        Route::Lists => view! {
            <ListsScreen runtime card picked=None/>
        }
        .into_any(),
        Route::List(id) => view! {
            <ListsScreen runtime card picked=Some(id)/>
        }
        .into_any(),
        Route::Groups | Route::Group(_) => view! {
            <crate::Screen>
                <crate::PageHeader
                    title="Groups"
                    description="Public and private groups with members, posts and channels"
                />
                <crate::Note>
                    "Groups are read with your session, which this render does not have. \
                     Open this address in the app to browse groups."
                </crate::Note>
            </crate::Screen>
        }
        .into_any(),
        Route::More => {
            let path = runtime.last_path().unwrap_or_else(|| route.path());
            let navigate = Some(Callback::new(move |path: String| runtime.navigate(path)));
            view! {
                <crate::route::screens::more::MoreScreen path=path on_navigate=navigate/>
            }
            .into_any()
        }
        Route::Mutes => view! {
            <PeopleList runtime id=String::new() kind=crate::pages::people::Kind::Mutes/>
        }
        .into_any(),
        Route::Blocks => view! {
            <PeopleList runtime id=String::new() kind=crate::pages::people::Kind::Blocks/>
        }
        .into_any(),
        Route::Feed => {
            let header = header.or_else(|| {
                let header: ChildrenFn = Arc::new(|| {
                    view! {
                        <crate::pages::compose::inline::StaticComposer
                            active=Signal::derive(|| "/home/feed".to_owned())
                        />
                    }
                    .into_any()
                });
                Some(header)
            });
            view! {
                <FeedScreen runtime card header/>
            }
            .into_any()
        }
        Route::Compose | Route::ComposeEdit(_) => {
            let edit = match route {
                Route::ComposeEdit(id) => Some(id),
                _ => None,
            };
            view! {
                <ComposeScreen runtime edit/>
            }
            .into_any()
        }
        Route::Settings(section) => view! {
            <SettingsScreen runtime section=crate::pages::settings::nav::SettingsSection::of(&section)/>
        }
        .into_any(),
        Route::Admin(section) => view! {
            <AdminScreen runtime section/>
        }
        .into_any(),
        Route::Moderation(section) => view! {
            <ModerationScreen runtime section/>
        }
        .into_any(),
        // A library is the account's own shelf, read with its session. The address still
        // answers so a shared link says where it leads instead of falling back to the feed.
        Route::Libraries | Route::Library(_) => view! {
            <crate::Screen>
                <crate::PageHeader
                    title="Libraries"
                    description="Your own posts, arranged into books"
                />
                <crate::Note>
                    "Libraries are read with your session, which this render does not have. 
                     Open this address in the app to open the shelf and its reader."
                </crate::Note>
            </crate::Screen>
        }
        .into_any(),
        other @ Route::OauthCallback => {
            let path = other.path();
            view! {
                <crate::Screen>
                    <crate::PageHeader title="Not available" description=path.clone()/>
                    <crate::Note>
                        "This screen is not available from a stateless render."
                    </crate::Note>
                </crate::Screen>
            }
            .into_any()
        }
    }
}

/// The surface a route cannot be drawn without, when it cannot.
///
/// A route outside this list is one every server answers — a timeline, a profile, a thread,
/// the composer — so it is never gated. Gating one of those would hide a page that works.
fn surface_of(route: &Route) -> Option<nodus_ui::capabilities::Surface> {
    use nodus_ui::capabilities::Surface;
    match route {
        Route::Feed => Some(Surface::Feed),
        Route::Admin(_) => Some(Surface::Admin),
        Route::Moderation(_) => Some(Surface::Moderation),
        Route::Libraries | Route::Library(_) => Some(Surface::Libraries),
        Route::Groups | Route::Group(_) => Some(Surface::Groups),
        Route::Lists | Route::List(_) => Some(Surface::Lists),
        Route::Saved(shelf) => match shelf.as_str() {
            "bookmarks" => Some(Surface::Bookmarks),
            _ => Some(Surface::Favourites),
        },
        Route::Scheduled => Some(Surface::Scheduled),
        Route::Notifications => Some(Surface::Notifications),
        Route::Search => Some(Surface::Search),
        Route::Directory => Some(Surface::Directory),
        Route::Messages => Some(Surface::Conversations),
        _ => None,
    }
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub(crate) fn TimelineScreen(
    runtime: Arc<dyn Runtime>,
    kind: TimelineKind,
    card: CardRenderer,
    #[prop(optional_no_strip)] header: Option<ChildrenFn>,
    #[prop(optional_no_strip)] banner: Option<ChildrenFn>,
    #[prop(optional_no_strip)] tabs: Option<ChildrenFn>,
) -> impl IntoView {
    let revision = runtime.revision();
    let initial = runtime.timeline(&kind);
    // The server paints a held page, so its first frame is not loading. The effect below
    // turns the spinner on only when the client actually has a first page to fetch.
    let loading = RwSignal::new(false);
    let in_flight = RwSignal::new(false);
    let error = RwSignal::new(
        initial
            .unavailable
            .then(|| "This timeline is not available without the app.".to_owned()),
    );
    let alive = Alive::new();

    let data = Memo::new({
        let runtime = Arc::clone(&runtime);
        let kind = kind.clone();
        move |_| {
            revision.get();
            runtime.timeline(&kind)
        }
    });
    let items = Signal::from(Memo::new(move |_| data.with(|d| d.items.clone())));
    let more = Signal::from(Memo::new(move |_| data.with(|d| d.cursor.is_some())));
    let has_items = Signal::from(Memo::new(move |_| data.with(|d| !d.items.is_empty())));

    let start = {
        let runtime = Arc::clone(&runtime);
        let kind = kind.clone();
        move |cursor: Option<String>| {
            if !alive.is_alive() || in_flight.get_untracked() {
                return;
            }
            in_flight.set(true);
            error.set(None);
            loading.set(true);
            let done = Callback::new(move |result: Result<(), String>| {
                alive.if_alive(|| {
                    in_flight.set(false);
                    loading.set(false);
                    if let Err(message) = result {
                        error.set(Some(message));
                    }
                });
            });
            runtime.load_timeline(kind.clone(), cursor, done);
        }
    };

    {
        let start = start.clone();
        Effect::new(move |_| {
            let waiting = !data.get_untracked().held && !data.get_untracked().unavailable;
            // The server paints a held page, so its first frame is not loading. Start the
            // client from that same frame and only show the spinner once the first fetch
            // is actually scheduled, or hydration sees two different trees.
            loading.set(waiting);
            if waiting {
                start(None);
            }
        });
    }

    let on_more = Callback::new({
        let start = start.clone();
        move |()| start(data.get_untracked().cursor)
    });
    let auto_more = runtime.infinite_more(
        Signal::derive(move || more.get() && !loading.get()),
        on_more,
    );
    let (title, description, empty_note) = copy(&kind);
    let rows: ChildrenFn = std::sync::Arc::new(move || {
        let card = std::sync::Arc::clone(&card);
        view! {
            <crate::pages::timeline::StatusList
                items=items
                card=card
                loading=loading
                more=more
                on_more=Some(on_more)
                auto_more=auto_more.clone()
                show_empty=false
            />
        }
        .into_any()
    });

    view! {
        <crate::pages::feed::FeedPage
            title=title
            description=description
            empty_note=empty_note
            header=header
            banner=banner
            tabs=tabs
            error=Signal::derive(move || error.get())
            loading=loading
            has_items=has_items
        >
            {rows()}
        </crate::pages::feed::FeedPage>
    }
}

fn copy(kind: &TimelineKind) -> (String, String, String) {
    match kind {
        TimelineKind::Home => (
            "Home".to_owned(),
            "Posts from the people you follow.".to_owned(),
            "The people you follow have not posted yet.".to_owned(),
        ),
        TimelineKind::Local => (
            "Local".to_owned(),
            "Posts from this instance.".to_owned(),
            "No one on this instance has posted yet.".to_owned(),
        ),
        TimelineKind::Federated => (
            "Federated".to_owned(),
            "Posts from instances this one knows about.".to_owned(),
            "No federated posts have arrived yet.".to_owned(),
        ),
        TimelineKind::Account(_) => (
            "Posts".to_owned(),
            "Posts from this account.".to_owned(),
            "This account has not posted yet.".to_owned(),
        ),
        TimelineKind::List(_) => (
            "List".to_owned(),
            "Posts from the accounts on this list.".to_owned(),
            "Nobody on this list has posted yet.".to_owned(),
        ),
        TimelineKind::Tag(name) => (
            format!("#{name}"),
            format!("Posts tagged #{name}."),
            format!("Nobody has posted with #{name} yet."),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every destination the chrome offers is an address, not client state: the rail, the
    /// settings strip and the editor all have to survive a reload and a shared link.
    #[test]
    fn every_destination_is_its_own_address() {
        let mut hrefs: Vec<&str> = Vec::new();
        for group in nodus_ui::components::rail::rail() {
            hrefs.extend(
                group
                    .destinations
                    .iter()
                    .map(|destination| destination.href),
            );
        }
        for section in SettingsSection::ALL {
            let path = Route::Settings(section.slug().to_owned()).path();
            // Owned strings cannot be borrowed into the list above, so they are checked
            // where they are made: the strip builds exactly this path.
            assert_eq!(Route::from_path(&path).path(), path);
        }
        hrefs.push(Route::StyleEditor.path().leak());
        for href in hrefs {
            let route = Route::from_path(href);
            assert_eq!(route.path(), href, "{href} does not parse to itself");
        }
    }

    struct LinkRuntime {
        web: Option<&'static str>,
        session: Option<&'static str>,
        status: Status,
    }

    impl Runtime for LinkRuntime {
        fn revision(&self) -> Signal<u64> {
            Signal::derive(|| 0)
        }

        fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
            TimelineReply::default()
        }

        fn load_timeline(
            &self,
            _kind: TimelineKind,
            _cursor: Option<String>,
            _done: Callback<Result<(), String>>,
        ) {
        }

        fn now_millis(&self) -> f64 {
            0.0
        }

        fn public_host(&self) -> Option<String> {
            self.web.map(str::to_owned)
        }

        fn session(&self) -> Option<SessionView> {
            self.session.map(|host| SessionView {
                host: host.to_owned(),
                account_id: "1".to_owned(),
                acct: "viewer@remote.test".to_owned(),
            })
        }

        fn session_host(&self) -> Option<String> {
            self.session.map(str::to_owned)
        }

        fn status(&self, id: &str) -> Option<Status> {
            (id == self.status.id).then(|| self.status.clone())
        }

        fn context(&self, id: &str) -> Option<Context> {
            (id == self.status.id).then(Context::default)
        }
    }

    fn status_by(acct: &str) -> Status {
        use nodus_client_core::model::{Account, Visibility};
        Status {
            id: "10".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            content: "<p>hello</p>".to_owned(),
            visibility: Visibility::Public,
            account: Account {
                id: "1".to_owned(),
                acct: acct.to_owned(),
                display_name: "Ada".to_owned(),
                note: String::new(),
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
                discoverable: None,
                indexable: None,
                noindex: None,
                fields: Vec::new(),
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

    fn render_links(
        web: Option<&'static str>,
        session: Option<&'static str>,
        host: &str,
        acct: &str,
    ) -> String {
        use leptos::prelude::RenderHtml as _;

        let runtime = Arc::new(LinkRuntime {
            web,
            session,
            status: status_by(acct),
        });
        let card: CardRenderer = Arc::new(|status, _gallery| {
            let author = nodus_ui::links::account_path(&status.account.acct);
            let thread = nodus_ui::links::status_path(
                &status.account.acct,
                &status.id,
                status.url.as_deref(),
            );
            view! {
                <a href=author data-author="">"author"</a>
                <a href=thread data-thread="">"thread"</a>
            }
            .into_any()
        });
        Owner::new().with(|| {
            RouteView(RouteViewProps {
                runtime,
                route: Route::Thread {
                    host: host.to_owned(),
                    id: "10".to_owned(),
                },
                card,
                header: None,
                banner: None,
            })
            .to_html()
        })
    }

    #[test]
    fn route_view_applies_the_link_host_rule_for_signed_out_and_remote_sessions() {
        let host_paint = render_links(Some("nodus.test"), None, "nodus.test", "ada");
        assert!(host_paint.contains("href=\"/@ada\""), "{host_paint}");
        assert!(host_paint.contains("href=\"/@ada/10\""), "{host_paint}");

        // The session's own instance is where a bare handle resolves, so its accounts stay
        // bare while an account of the deployment host has to name that host.
        let remote_session = render_links(Some("nodus.test"), Some("remote.test"), "", "ada");
        assert!(
            remote_session.contains("href=\"/@ada\""),
            "a remote session writes its own account bare: {remote_session}"
        );
        assert!(
            remote_session.contains("href=\"/@ada/10\""),
            "{remote_session}"
        );

        let host_account = render_links(
            Some("nodus.test"),
            Some("remote.test"),
            "",
            "bob@nodus.test",
        );
        assert!(
            host_account.contains("href=\"/@bob@nodus.test\""),
            "an account of the deployment host keeps that host from a remote session: {host_account}"
        );
        assert!(
            host_account.contains("href=\"/@bob@nodus.test/10\""),
            "{host_account}"
        );
    }

    #[test]
    fn action_result_carries_voted_poll() {
        let poll = Poll {
            id: "poll-1".to_owned(),
            expires_at: None,
            expired: false,
            multiple: false,
            votes_count: 1,
            voters_count: Some(1),
            voted: true,
            own_votes: vec![0],
            options: vec![],
            emojis: vec![],
        };
        let result = ActionResult::Poll(poll.clone());
        assert!(matches!(result, ActionResult::Poll(returned) if returned == poll));
    }
}
