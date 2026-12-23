//! Browser drag setup shared by every movable piece of the editor.
//!
//! The editor's own [`crate::session_style::Dragged`] payload lives in a reactive signal,
//! which the browser cannot see. Firefox only begins an HTML drag when `dragstart` writes
//! something to `dataTransfer`, even for a value no drop handler reads, so every draggable
//! gives it a `text/plain` label alongside the signal.

use leptos::ev::DragEvent;

/// Gives `dragstart` a `text/plain` payload so Firefox starts the drag.
///
/// The label is never read back: the drop handlers take the real payload from the editor's
/// drag signal. The browser still needs a non-empty transfer for the drag to begin.
pub fn start_drag(event: &DragEvent, label: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(transfer) = event.data_transfer() {
        let _ = transfer.set_data("text/plain", label);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (event, label);
}
