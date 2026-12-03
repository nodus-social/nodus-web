//! The account's own pictures: profile picture and header image, uploaded and applied.
//!
//! This is the settings editor's path, and only Settings uses it now. A published banner is
//! not here: it belongs to the session style, which has its own editor and its own upload
//! path. Keeping the two apart is what keeps an account header from standing in for a
//! profile banner.

use nodus_client_core::model::Account;
use nodus_pages::pages::settings::form::ProfileImage;

use crate::state::bridge::actions;

/// How many times to look again while the instance is still making the small copy.
const PROCESSING_POLLS: u8 = 30;

/// Reads the chosen file, uploads it, waits for a renderable copy, then applies it.
///
/// The settings pictures card is the only caller. A deferred upload
/// answers `202` with an id and no address; this keeps looking until the instance finishes,
/// and applies the attachment id either way: the write is the same, and the picture appears
/// as soon as the instance can render it.
pub(crate) async fn upload(
    kind: ProfileImage,
    file: web_sys::File,
    progress: impl Fn(u8) + 'static,
) -> Result<Account, String> {
    let buffer = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
        .await
        .map_err(|error| format!("Could not read the file: {error:?}"))?;
    let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
    // A browser may leave the type empty for an extension it does not know; the instance
    // sniffs the bytes anyway, so a PNG is the safe guess.
    let mime = if file.type_().is_empty() {
        String::from("image/png")
    } else {
        file.type_()
    };
    let mut media =
        actions::upload_media_with_progress(bytes, &mime, Some(&file.name()), progress).await?;
    // The instance answers before the preview copy exists, so a picture with no url yet is
    // still being processed: look again rather than applying an attachment nothing can render.
    for _ in 0..PROCESSING_POLLS {
        if media.url.is_some() || media.processing_state.as_deref() == Some("failed") {
            break;
        }
        gloo_timers::future::TimeoutFuture::new(400).await;
        let Ok(current) = actions::media_status(&media.id).await else {
            break;
        };
        media = current;
    }
    if media.processing_state.as_deref() == Some("failed") {
        return Err("The instance could not process that image.".to_owned());
    }
    match kind {
        ProfileImage::Avatar => actions::update_profile_images(Some(media.id), None).await,
        ProfileImage::Header => actions::update_profile_images(None, Some(media.id)).await,
    }
}
