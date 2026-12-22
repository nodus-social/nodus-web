//! A flag that says whether the component that created it is still mounted.
//!
//! Writing to a signal whose scope is gone panics, and on the browser that panic poisons
//! the single-threaded executor so every later task fails too. Async continuations that
//! touch component state guard their writes with [`Alive::if_alive`].

use std::cell::RefCell;

use leptos::prelude::on_cleanup;

thread_local! {
    static FLAGS: RefCell<Slots> = const { RefCell::new(Slots::new()) };
}

struct Slot {
    alive: bool,
    generation: u64,
}

struct Slots {
    slots: Vec<Slot>,
    free: Vec<usize>,
}

impl Slots {
    const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
        }
    }

    fn take(&mut self) -> (usize, u64) {
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index];
            slot.alive = true;
            slot.generation = slot.generation.wrapping_add(1);
            (index, slot.generation)
        } else {
            self.slots.push(Slot {
                alive: true,
                generation: 1,
            });
            (self.slots.len() - 1, 1)
        }
    }

    fn release(&mut self, index: usize, generation: u64) {
        if let Some(slot) = self.slots.get_mut(index)
            && slot.alive
            && slot.generation == generation
        {
            slot.alive = false;
            self.free.push(index);
        }
    }

    fn is_alive(&self, index: usize, generation: u64) -> bool {
        self.slots
            .get(index)
            .is_some_and(|slot| slot.alive && slot.generation == generation)
    }
}

/// Tracks whether the owning component is still mounted.
///
/// A handle keeps its slot's generation, so a slot released and reused by a later screen
/// cannot revive a stale handle and send a late answer into disposed signals.
#[derive(Debug, Clone, Copy)]
pub struct Alive {
    slot: usize,
    generation: u64,
}

impl Alive {
    /// Starts alive and flips to dead when the current reactive scope is cleaned up.
    ///
    /// Must be called inside a component body: outside any owner, `on_cleanup` has
    /// nothing to register with and the flag stays true forever.
    #[must_use]
    pub fn new() -> Self {
        let (slot, generation) = FLAGS.with(|flags| flags.borrow_mut().take());
        on_cleanup(move || {
            FLAGS.with(|flags| flags.borrow_mut().release(slot, generation));
        });
        Self { slot, generation }
    }

    /// Whether the component is still mounted.
    #[must_use]
    pub fn is_alive(self) -> bool {
        FLAGS.with(|flags| flags.borrow().is_alive(self.slot, self.generation))
    }

    /// Runs `write` only while the component is mounted.
    pub fn if_alive(self, write: impl FnOnce()) {
        if self.is_alive() {
            write();
        }
    }
}

impl Default for Alive {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{Alive, FLAGS};

    #[test]
    fn a_reused_slot_does_not_revive_a_stale_handle() {
        let (slot, generation) = FLAGS.with(|flags| flags.borrow_mut().take());
        let stale = Alive { slot, generation };
        assert!(stale.is_alive());

        FLAGS.with(|flags| flags.borrow_mut().release(slot, generation));
        assert!(!stale.is_alive());

        let (reused_slot, next_generation) = FLAGS.with(|flags| flags.borrow_mut().take());
        let fresh = Alive {
            slot: reused_slot,
            generation: next_generation,
        };
        assert_eq!(reused_slot, slot);
        assert_ne!(next_generation, generation);
        assert!(!stale.is_alive());
        assert!(fresh.is_alive());

        FLAGS.with(|flags| flags.borrow_mut().release(reused_slot, next_generation));
    }

    #[test]
    fn a_stale_release_does_not_end_the_new_owner() {
        let (slot, generation) = FLAGS.with(|flags| flags.borrow_mut().take());
        FLAGS.with(|flags| flags.borrow_mut().release(slot, generation));

        let (reused_slot, next_generation) = FLAGS.with(|flags| flags.borrow_mut().take());
        let fresh = Alive {
            slot: reused_slot,
            generation: next_generation,
        };
        FLAGS.with(|flags| flags.borrow_mut().release(slot, generation));

        assert!(fresh.is_alive());
        FLAGS.with(|flags| flags.borrow_mut().release(reused_slot, next_generation));
        assert!(!fresh.is_alive());
    }
}
