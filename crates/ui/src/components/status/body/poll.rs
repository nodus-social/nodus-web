//! A poll: one row per option and the button that sends the pick.

use leptos::prelude::*;
use nodus_client_core::model::Poll;

/// A poll: one row per option and the button that sends the pick.
///
/// The picked options are this component's own state, because picking is not a status
/// change. With no `on_vote` every row and the button keep their box and their bars and are
/// disabled instead: the server paints the same poll a signed-out reader sees.
#[component]
pub(super) fn PollBlock(
    /// The poll to draw.
    poll: Poll,
    /// Sends the picked options; absent where there is nowhere to send them.
    #[prop(optional)]
    on_vote: Option<Callback<(String, Vec<usize>)>>,
) -> impl IntoView {
    let Poll {
        id,
        multiple,
        expired,
        voted,
        votes_count,
        options,
        ..
    } = poll;
    let (picked, set_picked) = signal(Vec::<usize>::new());
    let (error, set_error) = signal(None::<String>);
    // A closed, already-voted or unreachable poll stays pressable nowhere: the instance
    // refuses it, and a button that cannot work should not look like one.
    let locked = on_vote.is_none() || voted || expired;
    let total: u64 = options.iter().filter_map(|option| option.votes_count).sum();
    let tally = if expired {
        "Poll closed".to_owned()
    } else {
        format!("{votes_count} votes")
    };
    let id = StoredValue::new(id);
    let choose = move |index: usize| {
        set_picked.update(|picked| {
            if !multiple {
                picked.clear();
                picked.push(index);
                return;
            }
            if let Some(position) = picked.iter().position(|choice| *choice == index) {
                picked.remove(position);
            } else {
                picked.push(index);
            }
        });
    };

    let vote = move |()| {
        let Some(on_vote) = on_vote else {
            return;
        };
        let choices = picked.get_untracked();
        if choices.is_empty() {
            set_error.set(Some("Pick an option first.".to_owned()));
            return;
        }
        set_error.set(None);
        on_vote.run((id.get_value(), choices));
    };

    // Collected outside the macro: a turbofish inside `view!` ends the tag early.
    let rows = move || options.clone().into_iter().enumerate().collect::<Vec<_>>();

    view! {
        <div class="rounded-box border border-base-300 p-3">
            <For
                each=rows
                key=|(index, option)| (*index, option.title.clone())
                let:entry
            >
                {
                    let (index, option) = entry;
                    view! {
                        <PollOption
                            index=index
                            title=option.title
                            votes=option.votes_count.unwrap_or(0)
                            total=total
                            locked=locked
                            picked=picked
                            pick=Callback::new(choose)
                        />
                    }
                }
            </For>
            <div class="flex items-center justify-between gap-2">
                <span class="text-xs opacity-60">{tally}</span>
                <button class="btn btn-primary btn-sm" disabled=locked on:click=move |_| vote(())>
                    "Vote"
                </button>
            </div>
            <Show when=move || error.get().is_some()>
                <p class="text-error mt-1 text-xs">{move || error.get().unwrap_or_default()}</p>
            </Show>
        </div>
    }
}

/// One option line, with a bar showing its share.
#[component]
fn PollOption(
    /// Where the option sits in the poll.
    index: usize,
    /// The label, plain text.
    title: String,
    /// Votes for it; zero when the instance withholds counts.
    votes: u64,
    /// Votes for the whole poll, the denominator of the bar.
    total: u64,
    /// Whether the row can be pressed at all.
    locked: bool,
    /// The options the reader has picked.
    picked: ReadSignal<Vec<usize>>,
    /// Picks or unpicks this option.
    pick: Callback<usize>,
) -> impl IntoView {
    // `checked_div` rather than a guard: a poll with no votes at all has no share, and the
    // expression says so without a branch that a later edit could invert.
    let share = votes
        .checked_mul(100)
        .and_then(|scaled| scaled.checked_div(total))
        .unwrap_or(0);

    view! {
        <button
            class="mb-2 w-full rounded-box border border-base-300 px-3 py-2 text-left text-sm hover:border-primary"
            class:border-primary=move || picked.get().contains(&index)
            disabled=locked
            on:click=move |_| pick.run(index)
        >
            <span class="flex items-center justify-between gap-2">
                <span>{title}</span>
                <span class="text-xs opacity-60">{format!("{votes} · {share}%")}</span>
            </span>
            <span class="mt-1 block h-1 w-full rounded bg-base-300">
                <span class="block h-1 rounded bg-primary" style=format!("width: {share}%")></span>
            </span>
        </button>
    }
}
