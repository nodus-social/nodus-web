//! Non-blocking toast notifications with optional Undo support.
//!
//! Mounted alongside browser-only chrome (`MobileBar`, `ImageModal`) so it never
//! interferes with SSR hydration.

use std::cell::RefCell;

use leptos::prelude::*;

/// One active toast message.
#[derive(Clone)]
pub struct ToastItem {
    pub id: u64,
    pub message: String,
    pub undo: Option<Callback<()>>,
}

thread_local! {
    static NEXT_ID: RefCell<u64> = const { RefCell::new(1) };
    static TOAST: RefCell<Option<RwSignal<Option<ToastItem>>>> = const { RefCell::new(None) };
}

fn slot() -> RwSignal<Option<ToastItem>> {
    TOAST.with_borrow_mut(|cell| *cell.get_or_insert_with(|| RwSignal::new(None)))
}

/// Shows a non-blocking toast at the bottom of the viewport, auto-dismissing after 5s.
pub fn push(message: impl Into<String>, undo: Option<Callback<()>>) {
    let id = NEXT_ID.with_borrow_mut(|n| {
        let current = *n;
        *n = current.wrapping_add(1);
        current
    });
    let signal = slot();
    signal.set(Some(ToastItem {
        id,
        message: message.into(),
        undo,
    }));

    #[cfg(target_arch = "wasm32")]
    {
        gloo_timers::callback::Timeout::new(5_000, move || {
            if signal.get_untracked().is_some_and(|item| item.id == id) {
                signal.set(None);
            }
        })
        .forget();
    }
}

/// Dismisses the currently visible toast, if any.
pub fn dismiss() {
    slot().set(None);
}

/// Renders the active toast as a non-blocking floating bar (`role="status"`).
#[component]
pub fn ToastHost() -> impl IntoView {
    let active = slot();
    view! {
        <Show when=move || active.get().is_some()>
            {move || {
                active.get().map(|item| {
                    let undo = item.undo;
                    view! {
                        <div
                            class="fixed bottom-16 left-1/2 z-50 w-[min(92vw,26rem)] -translate-x-1/2 xl:bottom-6"
                            role="status"
                            aria-live="polite"
                            data-toast=""
                        >
                            <div class="alert flex items-center justify-between gap-2 border border-base-300 bg-base-100 py-2.5 pl-4 pr-2 text-sm shadow-lg">
                                <span class="min-w-0 flex-1">{item.message}</span>
                                <div class="flex shrink-0 items-center gap-1">
                                    {undo.map(|undo| {
                                        view! {
                                            <button
                                                type="button"
                                                class="btn btn-primary btn-xs"
                                                on:click=move |_| {
                                                    dismiss();
                                                    undo.run(());
                                                }
                                            >
                                                "Undo"
                                            </button>
                                        }
                                    })}
                                    <button
                                        type="button"
                                        class="btn btn-ghost btn-xs"
                                        aria-label="Dismiss notification"
                                        on:click=move |_| dismiss()
                                    >
                                        "\u{2715}"
                                    </button>
                                </div>
                            </div>
                        </div>
                    }
                })
            }}
        </Show>
    }
}
