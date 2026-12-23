//! One `XMLHttpRequest` as a future.
//!
//! The upload paths build their requests by hand: a `Promise` settled from the load,
//! error, abort and timeout events, an optional progress handler on the upload, and a
//! future that waits for the promise. Each event handler is a wasm-bindgen [`Closure`]
//! that is callable only while the Rust value lives. Forgetting it leaks a closure per
//! upload; dropping it while the request is in flight leaves the browser holding a freed
//! function. This module owns the closures until the request settles, detaches every
//! listener, and then lets them drop.

use std::rc::Rc;

use wasm_bindgen::JsCast as _;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;

/// The handlers that settle the promise: load resolves, and error, abort or timeout rejects.
type Settle = (Closure<dyn FnMut()>, Closure<dyn FnMut()>);

/// Why a request did not produce a response.
pub(super) enum Failure {
    /// The browser refused to build or send the request.
    Refused,
    /// The browser reported the request failed, was aborted, or timed out.
    Interrupted,
}

/// The listeners attached to one request, removed when this value drops.
struct Settlers {
    xhr: web_sys::XmlHttpRequest,
    upload: Option<web_sys::XmlHttpRequestUpload>,
    // Held for their destructors only: `Drop` clears the listeners before these drop.
    _loaded: Closure<dyn FnMut()>,
    _failed: Closure<dyn FnMut()>,
    _progress: Option<Closure<dyn FnMut(web_sys::ProgressEvent)>>,
}

impl Drop for Settlers {
    fn drop(&mut self) {
        self.xhr.set_onload(None);
        self.xhr.set_onerror(None);
        self.xhr.set_onabort(None);
        self.xhr.set_ontimeout(None);
        if let Some(upload) = &self.upload {
            upload.set_onprogress(None);
        }
    }
}

/// Sends `xhr` and waits until the browser reports it succeeded or failed.
///
/// `progress`, when present, receives the share of the body sent so far. `send` is the
/// body-specific call (`FormData` or bytes); it runs after the handlers are attached,
/// because `XMLHttpRequest` has to have them before `send` starts the request.
pub(super) async fn send(
    xhr: &web_sys::XmlHttpRequest,
    progress: Option<Rc<dyn Fn(u8)>>,
    send: impl FnOnce(&web_sys::XmlHttpRequest) -> Result<(), JsValue>,
) -> Result<(), Failure> {
    let upload = match &progress {
        Some(_) => Some(xhr.upload().map_err(|_| Failure::Refused)?),
        None => None,
    };
    let ticker = progress.map(|on_progress| {
        Closure::<dyn FnMut(web_sys::ProgressEvent)>::new(move |event: web_sys::ProgressEvent| {
            if event.length_computable() && event.total() > 0.0 {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a share of the body is a whole percentage"
                )]
                let percent = ((event.loaded() / event.total()) * 100.0) as u8;
                on_progress(percent);
            }
        })
    });
    if let (Some(target), Some(ticker)) = (&upload, &ticker) {
        target.set_onprogress(Some(ticker.as_ref().unchecked_ref()));
    }

    let mut handlers: Option<Settle> = None;
    let promise = js_sys::Promise::new(&mut |resolve, reject| {
        let loaded = Closure::<dyn FnMut()>::new({
            let resolve = resolve.clone();
            let xhr = xhr.clone();
            move || {
                resolve.call1(&JsValue::NULL, &xhr).ok();
            }
        });
        let failed = Closure::<dyn FnMut()>::new({
            let reject = reject.clone();
            move || {
                reject.call0(&JsValue::NULL).ok();
            }
        });
        xhr.set_onload(Some(loaded.as_ref().unchecked_ref()));
        xhr.set_onerror(Some(failed.as_ref().unchecked_ref()));
        xhr.set_onabort(Some(failed.as_ref().unchecked_ref()));
        xhr.set_ontimeout(Some(failed.as_ref().unchecked_ref()));
        handlers = Some((loaded, failed));
    });
    // `Promise::new` runs its executor synchronously, so the handlers are always set by
    // the time it returns; the check keeps that assumption from being a panic.
    let Some((loaded, failed)) = handlers else {
        return Err(Failure::Refused);
    };
    let settlers = Settlers {
        xhr: xhr.clone(),
        upload,
        _loaded: loaded,
        _failed: failed,
        _progress: ticker,
    };
    send(xhr).map_err(|_| Failure::Refused)?;
    let outcome = JsFuture::from(promise)
        .await
        .map(|_| ())
        .map_err(|_| Failure::Interrupted);
    drop(settlers);
    outcome
}
