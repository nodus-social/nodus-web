//! The moderation area: one section at a time, behind the staff gate.
//!
//! The area and its sections were drawn in the client, so the server had nothing to paint
//! for `/moderation/{section}` beyond the chrome. The heading, the gate and the sidebar are one
//! tree now; the section's body arrives as `children`, because each body reads its own list
//! and a page may not fetch. The section enum lives here rather than in the client for the
//! same reason the sidebar does: it is the sidebar's data, and one definition keeps the slug in
//! the address and the word on the link from drifting apart.

use leptos::prelude::*;

use crate::PageHeader;
use crate::chrome::{StaffGate, StaffStanding};

use self::nav::ModerationNav;

pub mod accounts;
pub mod appeals;
pub mod federation;
pub mod flags;
pub mod media;
pub mod nav;
pub mod registrations;
pub mod reports;
pub mod rules;

/// The people lists (`/accounts/{id}/followers` and the viewer's mutes and blocks) share this
/// directory with the staff sections they are not part of; the file keeps the path the tree
/// gives it.
#[path = "[section]/mod.rs"]
pub mod people;

/// One section of the moderation area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// The report queue.
    Reports,
    /// People who disagreed with a decision about their own account.
    Appeals,
    /// Content the scanners flagged.
    Scans,
    /// Attachments a content set caught, waiting for a person.
    Media,
    /// Account standing.
    Accounts,
    /// Who is waiting to be let in.
    Registrations,
    /// Domains this instance refuses.
    Federation,
    /// Patterns the instance applies without a person.
    Rules,
}

impl Section {
    /// Every section, in the order the area has always listed them.
    ///
    /// The sidebar regroups these without renaming any; the order here is what keeps each
    /// group's rows in the order operators already know.
    pub const ALL: [Self; 8] = [
        Self::Reports,
        Self::Appeals,
        Self::Scans,
        Self::Media,
        Self::Accounts,
        Self::Registrations,
        Self::Federation,
        Self::Rules,
    ];

    /// The last path segment, which is also the sidebar link's key.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Reports => "reports",
            Self::Appeals => "appeals",
            Self::Scans => "scans",
            Self::Media => "media",
            Self::Accounts => "accounts",
            Self::Registrations => "registrations",
            Self::Federation => "federation",
            Self::Rules => "rules",
        }
    }

    /// The section an address names; anything else is the queue.
    #[must_use]
    pub fn of(slug: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|section| section.slug() == slug)
            .unwrap_or(Self::Reports)
    }

    /// The word on the link.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Reports => "Reports",
            Self::Appeals => "Appeals",
            Self::Scans => "Scans",
            Self::Media => "Media",
            Self::Accounts => "Accounts",
            Self::Registrations => "Registrations",
            Self::Federation => "Federation",
            Self::Rules => "Rules",
        }
    }

    /// The sentence on hover: what the section is for.
    #[must_use]
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Reports => "Posts someone reported, and what was decided",
            Self::Appeals => "People who disagreed with a decision about their account",
            Self::Scans => "What the scanners found, and what a person decided",
            Self::Media => "Attachments a content set caught, and what was decided",
            Self::Accounts => "Look an account up, and act on it",
            Self::Registrations => "Who is waiting, and how somebody may join",
            Self::Federation => "Domains this instance refuses",
            Self::Rules => "Patterns the instance applies to posts without a person",
        }
    }
}

/// The moderation area for one section.
///
/// The body is the caller's: each section reads its own list, and the page owns everything
/// around it — heading, gate, sidebar — so the order of those three cannot differ between the
/// paints.
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
#[component]
pub fn ModerationPage(
    /// The slug the address names.
    #[prop(into)]
    active: String,
    /// What the staff probe answered, or `None` while it is out.
    standing: Signal<Option<StaffStanding>>,
    /// The section slugs the instance advertises, or `None` for all of them.
    ///
    /// The `/api/v1/meta` answer arrives after the first paint, so this is a signal: a sidebar
    /// frozen at the first paint would keep offering a section the instance does not serve.
    /// The server, which has no probe, passes nothing and draws every link.
    #[prop(optional_no_strip)]
    shown: Option<Signal<Vec<String>>>,
    /// Asks for the wider token, then retries the probe. Absent where nobody can ask.
    #[prop(optional_no_strip)]
    on_grant: Option<Callback<()>>,
    /// Asks the probe again, for the arms that end on "try later" rather than on an action.
    #[prop(optional_no_strip)]
    on_retry: Option<Callback<()>>,
    /// The last probe or grant failure, shown beside the gate. Absent on the server.
    #[prop(optional_no_strip)]
    error: Option<Signal<Option<String>>>,
    /// Whether a grant is on its way to the instance, so the gate can hold its button.
    #[prop(optional_no_strip)]
    granting: Option<Signal<bool>>,
    /// Opens a section inside the app, by slug. Absent on the server.
    #[prop(optional)]
    on_navigate: Option<Callback<String>>,
    /// The section body.
    children: ChildrenFn,
) -> impl IntoView {
    let here = Section::of(&active);
    let here_signal = Signal::derive(move || here);
    // The sidebar is reactive: `children` is a `ChildrenFn` and the filter reads a signal,
    // so a section the instance advertises later appears without a reload.
    let navigate = on_navigate.map(|navigate| {
        Callback::new(move |section: Section| navigate.run(section.slug().to_owned()))
    });

    view! {
        <section class="mx-auto flex w-full max-w-5xl flex-col gap-3 px-2">
            <PageHeader
                title="Moderation"
                description="Decisions about people: reports, accounts, registrations and blocked domains"
            />

            <StaffGate
                standing=standing
                on_grant=on_grant
                on_retry=on_retry
                error=error
                granting=granting
            >
                <div class="grid w-full grid-cols-1 gap-4 xl:grid-cols-[12rem_minmax(0,1fr)] xl:gap-6">
                    <div class="min-w-0 xl:col-start-1 xl:row-span-2">
                        <ModerationNav section=here_signal shown=shown on_navigate=navigate/>
                    </div>
                    <div class="flex min-w-0 max-w-2xl flex-col gap-3 xl:col-start-2">
                        {children()}
                    </div>
                </div>
            </StaffGate>
        </section>
    }
}

/// What one batch of moderation asked for.
///
/// The accounts and the reports batch answer the same way — a result per id, because a
/// selection of two hundred is two hundred decisions and three of them may be refused — so
/// the shape is here rather than twice beside the two lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BulkOutcome {
    /// How many ids the instance changed.
    pub applied: u64,
    /// The ids it refused, each with the sentence it gave for that id.
    pub refusals: Vec<(String, String)>,
}

impl BulkOutcome {
    /// The instance's sentence for one id, when it refused that id.
    #[must_use]
    pub fn refusal_for(&self, id: &str) -> Option<String> {
        self.refusals
            .iter()
            .find(|(refused, _)| refused == id)
            .map(|(_, why)| why.clone())
    }

    /// One line for the batch as a whole, drawn above the list it was applied to.
    #[must_use]
    pub fn summary(&self) -> String {
        let refused = self.refusals.len();
        if refused == 0 {
            return format!("{} applied.", self.applied);
        }
        if self.applied == 0 {
            return format!("All {refused} refused. The reason is on each row.");
        }
        format!(
            "{} applied, {refused} refused. The reason is on each refused row.",
            self.applied
        )
    }
}

/// The actions `POST /admin/accounts/bulk` accepts, in the order the bar offers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountBulkAction {
    /// Let an account in.
    Approve,
    /// Refuse it, and leave it refused.
    Reject,
    /// Quiet it without removing it.
    Silence,
    /// Remove it.
    Suspend,
    /// Put it back in good standing.
    Enable,
    /// Lift a silence.
    Unsilence,
    /// Lift a suspension.
    Unsuspend,
}

impl AccountBulkAction {
    /// Every action, in the order the bar offers them.
    pub const ALL: [Self; 7] = [
        Self::Approve,
        Self::Reject,
        Self::Silence,
        Self::Suspend,
        Self::Enable,
        Self::Unsilence,
        Self::Unsuspend,
    ];

    /// The word the API takes.
    #[must_use]
    pub const fn wire(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::Silence => "silence",
            Self::Suspend => "suspend",
            Self::Enable => "enable",
            Self::Unsilence => "unsilence",
            Self::Unsuspend => "unsuspend",
        }
    }

    /// The word on the option.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Approve => "Approve",
            Self::Reject => "Reject",
            Self::Silence => "Silence",
            Self::Suspend => "Suspend",
            Self::Enable => "Restore",
            Self::Unsilence => "Unsilence",
            Self::Unsuspend => "Unsuspend",
        }
    }
}

/// The actions `POST /admin/reports/bulk` accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportBulkAction {
    /// Claim the reports for one account.
    Assign,
    /// Close them with one note.
    Resolve,
    /// Put them back in the queue.
    Reopen,
}

impl ReportBulkAction {
    /// Every action, in the order the bar offers them.
    pub const ALL: [Self; 3] = [Self::Assign, Self::Resolve, Self::Reopen];

    /// The word the API takes.
    #[must_use]
    pub const fn wire(self) -> &'static str {
        match self {
            Self::Assign => "assign",
            Self::Resolve => "resolve",
            Self::Reopen => "reopen",
        }
    }

    /// The word on the option.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Assign => "Assign",
            Self::Resolve => "Resolve",
            Self::Reopen => "Reopen",
        }
    }
}

/// One batch request the caller has to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountBatch {
    /// The accounts the moderator ticked.
    pub ids: Vec<String>,
    /// What to do with them.
    pub action: AccountBulkAction,
    /// The sentence that goes in the log.
    pub reason: String,
}

/// One batch request against the report queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportBatch {
    /// The reports the moderator ticked.
    pub ids: Vec<String>,
    /// What to do with them.
    pub action: ReportBulkAction,
    /// The account to claim them for, when the action is `Assign`.
    pub assignee: Option<String>,
    /// The decision's note, when the action is `Resolve`.
    pub note: String,
}
