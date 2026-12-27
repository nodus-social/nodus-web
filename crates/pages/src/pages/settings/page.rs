//! The Settings page shell: its heading, its sidebar and the slot the cards fill.
//!
//! The heading is the section's own, not the word "Settings": the sidebar already says which
//! area this is, and a heading that names the section is what tells a reader where they are.
//! Wide screens put the grouped sidebar beside the cards; below the breakpoint the sidebar
//! collapses into a disclosure above them, so the heading comes first in the reading order.

use leptos::prelude::*;

use crate::PageHeader;
use crate::capabilities::UnservedNotice;

use super::nav::{SettingsNav, SettingsSection};

/// The page around the settings cards.
///
/// The section is gated here rather than in every card: a direct visit to a section the
/// sidebar did not draw must still say why, and one guard covers both paints and every
/// section.
///
/// The gate answers a `bool` through [`Show`], which rebuilds its children only when that
/// boolean flips. The capability answer is derived from the SDK revision, so it is re-read
/// on every state change — but a revision that leaves this section drawn must not cost the
/// card its identity, because a card's own state (a save confirmation, a suggestion it has
/// already taken) lives in its components. Deciding the gate in the render closure instead
/// built a fresh subtree on every revision, so a save or a POST remounted the card it had
/// just updated. A late-arriving answer still flips the gate: `Show`'s memo recomputes with
/// the revision, and unmounts the card only when the answer really says the section is
/// absent.
#[component]
pub fn SettingsPage(
    #[prop(into)] section: Signal<SettingsSection>,
    #[prop(optional_no_strip)] on_navigate: Option<Callback<SettingsSection>>,
    children: ChildrenFn,
) -> impl IntoView {
    let at = crate::capabilities::serves();
    let drawn = move || section.get().drawn(at.get().as_ref());
    let sentence = move || section.get().absent();
    view! {
        <section class="mx-auto grid w-full max-w-5xl grid-cols-1 items-start gap-4 px-2 xl:grid-cols-[12rem_minmax(0,1fr)] xl:grid-rows-[auto_1fr] xl:gap-6">
            <div class="xl:col-start-2 xl:row-start-1">
                {move || {
                    let section = section.get();
                    view! { <PageHeader title=section.label() description=section.hint()/> }
                }}
            </div>
            <div class="xl:col-start-1 xl:row-span-2 xl:row-start-1">
                <SettingsNav section=section on_navigate=on_navigate/>
            </div>
            <div class="flex min-w-0 max-w-2xl flex-col gap-3 xl:col-start-2 xl:row-start-2">
                <Show
                    when=drawn
                    fallback=move || view! { <UnservedNotice sentence=sentence()/> }
                >
                    {children()}
                </Show>
            </div>
        </section>
    }
}
