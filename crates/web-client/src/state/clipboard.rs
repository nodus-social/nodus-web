//! The browser clipboard, one helper for the screens that copy a link.

/// Writes `text` to the clipboard, or returns a sentence the screen can show when the
/// browser refuses or has no clipboard at all.
pub(crate) async fn write_text(text: &str) -> Result<(), String> {
    let clipboard = web_sys::window()
        .ok_or_else(|| "This browser has no clipboard access.".to_owned())?
        .navigator()
        .clipboard();
    wasm_bindgen_futures::JsFuture::from(clipboard.write_text(text))
        .await
        .map_err(|_| "The browser refused clipboard access.".to_owned())?;
    Ok(())
}
