//! Admin-gated private bridge to `nodus-aio` (`/api/admin/aio/*`).
//!
//! Double security gate (`INV-HOST-01`):
//! 1. If AIO is disabled or unreachable (never seen healthy via `GET /api/health`),
//!    `GET /api/admin/aio/status` answers `200 { "enabled": false }` and every other
//!    `/api/admin/aio/*` route answers `404` when `aio_url` is unset.
//! 2. When enabled, EVERY route requires a valid `nodus-web` session cookie AND confirms
//!    via `verify_credentials` against `NODUS_HYDRATE_URL` (or the session's instance host
//!    when unset) that the caller is an administrator (`staff_role == "admin"` or
//!    `role.name == "Admin"`). Unauthenticated callers receive `401`; non-admins receive `403`.
//! 3. The `nodus_aio_session` cookie is proxied between browser
//!    (`Path=/api/admin/aio; HttpOnly; SameSite=Strict`) and `nodus-aio` so the AIO
//!    passphrase stays enforced independently.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::App;

const DEFAULT_AIO_SOCKET: &str = "/var/run/app/aio.sock";
const AIO_COOKIE: &str = "nodus_aio_session";
const AIO_COOKIE_PATH: &str = "/api/admin/aio";
const MAX_REQUEST_BYTES: usize = 1024 * 1024;
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 64 * 1024;
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const PROBE_NEGATIVE_TTL: Duration = Duration::from_secs(15);
const VERIFY_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const STACK_TIMEOUT: Duration = Duration::from_secs(300);
const MASTER_TIMEOUT: Duration = Duration::from_secs(180);

/// Tracks whether the configured AIO upstream has ever responded healthy.
///
/// Negative results are cached for [`PROBE_NEGATIVE_TTL`] so non-AIO deployments do not
/// repeatedly pay connection/timeout overhead. Once `seen_healthy` latches to `true`,
/// negative suppression is bypassed so temporary master restarts still trigger UI polling.
#[derive(Debug, Default)]
pub(crate) struct AioProbeState {
    seen_healthy: AtomicBool,
    last_check: RwLock<Option<(Instant, bool)>>,
}

impl AioProbeState {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub(crate) fn seen_healthy(&self) -> bool {
        self.seen_healthy.load(Ordering::Acquire)
    }

    fn cached_negative(&self) -> bool {
        let Ok(guard) = self.last_check.read() else {
            return false;
        };
        matches!(*guard, Some((at, false)) if at.elapsed() < PROBE_NEGATIVE_TTL)
    }

    fn record_healthy(&self) {
        self.seen_healthy.store(true, Ordering::Release);
        if let Ok(mut guard) = self.last_check.write() {
            *guard = Some((Instant::now(), true));
        }
    }

    fn record_unhealthy(&self) {
        if let Ok(mut guard) = self.last_check.write() {
            *guard = Some((Instant::now(), false));
        }
    }
}

/// Reads an optional URL env var, treating blank/whitespace-only values as unset.
#[must_use]
pub(crate) fn env_url(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Detects the `nodus-aio` control endpoint from `NODUS_AIO_URL` or the default socket.
///
/// Explicit disable values (`0`, `false`, `off`, `none`, `disabled`, case-insensitive)
/// return `None`. When unset or blank, falls back to `unix:/var/run/app/aio.sock` if that
/// socket path exists.
#[must_use]
pub(crate) fn detect_aio_url() -> Option<String> {
    let env_val = std::env::var("NODUS_AIO_URL").ok();
    detect_aio_url_with(env_val.as_deref(), std::path::Path::new(DEFAULT_AIO_SOCKET))
}

fn detect_aio_url_with(env_val: Option<&str>, socket_path: &std::path::Path) -> Option<String> {
    if let Some(raw) = env_val {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            if matches!(
                trimmed.to_ascii_lowercase().as_str(),
                "0" | "false" | "off" | "none" | "disabled"
            ) {
                return None;
            }
            return Some(trimmed.to_owned());
        }
    }
    std::fs::symlink_metadata(socket_path)
        .is_ok()
        .then(|| format!("unix:{}", socket_path.display()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum UpstreamTarget {
    Http(String),
    Unix(PathBuf),
}

impl UpstreamTarget {
    fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("empty upstream URL".to_owned());
        }
        if let Some(path) = trimmed
            .strip_prefix("unix://")
            .or_else(|| trimmed.strip_prefix("unix:"))
        {
            let path = path.trim();
            if path.is_empty() {
                return Err("unix upstream URL is missing a socket path".to_owned());
            }
            return Ok(Self::Unix(PathBuf::from(path)));
        }
        let parsed = url::Url::parse(trimmed).map_err(|error| format!("invalid URL: {error}"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(format!("unsupported upstream scheme: {}", parsed.scheme()));
        }
        Ok(Self::Http(trimmed.trim_end_matches('/').to_owned()))
    }
}

#[derive(Debug)]
struct UpstreamResponse {
    status: StatusCode,
    body: Vec<u8>,
    set_cookie: Option<String>,
    content_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Credentials {
    #[serde(default)]
    role: Option<Role>,
    #[serde(default)]
    staff_role: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Role {
    #[serde(default)]
    name: String,
}

impl Credentials {
    fn is_admin(&self) -> bool {
        if let Some(staff_role) = self.staff_role.as_deref() {
            return staff_role.trim() == "admin";
        }
        self.role
            .as_ref()
            .is_some_and(|role| role.name.trim() == "Admin")
    }
}

fn json_error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn is_https_request(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|proto| {
            proto
                .split(',')
                .next()
                .is_some_and(|first| first.trim().eq_ignore_ascii_case("https"))
        })
}

fn extract_aio_cookie(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').find_map(|pair| {
        let (name, value) = pair.trim().split_once('=')?;
        (name == AIO_COOKIE && !value.is_empty()).then(|| value.to_owned())
    })
}

fn is_aio_set_cookie(value: &str) -> bool {
    let first = value.split(';').next().unwrap_or("");
    first.trim_start().starts_with(&format!("{AIO_COOKIE}="))
}

fn rewrite_set_cookie(raw: &str, secure_hint: bool) -> Option<String> {
    let mut parts = raw.split(';');
    let pair = parts.next()?.trim();
    let value = pair.strip_prefix(&format!("{AIO_COOKIE}="))?;
    let mut max_age: Option<String> = None;
    let mut secure = secure_hint;

    for attr in parts {
        let trimmed = attr.trim();
        if trimmed.eq_ignore_ascii_case("secure") {
            secure = true;
        } else if let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case("max-age")
        {
            let v = v.trim();
            if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
                max_age = Some(v.to_owned());
            }
        }
    }

    let mut out =
        format!("{AIO_COOKIE}={value}; HttpOnly; SameSite=Strict; Path={AIO_COOKIE_PATH}");
    if let Some(age) = max_age {
        out.push_str("; Max-Age=");
        out.push_str(&age);
    }
    if secure {
        out.push_str("; Secure");
    }
    Some(out)
}

fn valid_role(role: &str) -> bool {
    !role.is_empty()
        && role.len() <= 32
        && role
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Checks `NODUS_AIO_URL`, caller session, and administrator role.
/// Returns `Ok(target)` when authorized, or an error `Response` (`404` / `401` / `403` / `500`).
async fn authorize(app: &App, headers: &HeaderMap) -> Result<UpstreamTarget, Response> {
    let Some(raw_aio_url) = app.aio_url.as_deref() else {
        return Err(json_error(
            StatusCode::NOT_FOUND,
            "AIO management is not enabled.",
        ));
    };
    let target = UpstreamTarget::parse(raw_aio_url)
        .map_err(|error| json_error(StatusCode::INTERNAL_SERVER_ERROR, &error))?;

    let Some(session) = crate::session_of(app, headers) else {
        return Err(json_error(
            StatusCode::UNAUTHORIZED,
            "Authentication required.",
        ));
    };

    verify_admin(app.hydrate_url.as_deref(), &session).await?;
    Ok(target)
}

async fn verify_admin(
    hydrate_url: Option<&str>,
    session: &crate::session::Session,
) -> Result<(), Response> {
    let response = if let Some(raw_hydrate) = hydrate_url {
        let target = UpstreamTarget::parse(raw_hydrate).map_err(|error| {
            tracing::warn!(%error, "invalid NODUS_HYDRATE_URL for AIO admin check");
            json_error(
                StatusCode::FORBIDDEN,
                "Could not verify administrator privileges.",
            )
        })?;
        send_upstream(
            &target,
            Method::GET,
            "/api/v1/accounts/verify_credentials",
            None,
            Some(session.token.as_str()),
            None,
            VERIFY_TIMEOUT,
        )
        .await
    } else {
        send_public_verify(&session.host, &session.token).await
    };

    let upstream = response.map_err(|error| {
        tracing::warn!(%error, "failed to verify administrator privileges for AIO");
        json_error(
            StatusCode::FORBIDDEN,
            "Could not verify administrator privileges.",
        )
    })?;

    if upstream.status == StatusCode::UNAUTHORIZED {
        return Err(json_error(
            StatusCode::UNAUTHORIZED,
            "Authentication required.",
        ));
    }
    if !upstream.status.is_success() {
        return Err(json_error(
            StatusCode::FORBIDDEN,
            "Administrator access is required.",
        ));
    }
    let creds: Credentials = serde_json::from_slice(&upstream.body).map_err(|error| {
        tracing::warn!(%error, "unreadable verify_credentials response for AIO");
        json_error(
            StatusCode::FORBIDDEN,
            "Could not verify administrator privileges.",
        )
    })?;
    if !creds.is_admin() {
        return Err(json_error(
            StatusCode::FORBIDDEN,
            "Administrator access is required.",
        ));
    }
    Ok(())
}

async fn send_public_verify(host: &str, token: &str) -> Result<UpstreamResponse, String> {
    let instance = nodus_client_core::Instance::parse(host).map_err(|error| error.to_string())?;
    crate::validate::validate_instance_url(&instance.base)?;
    let http = crate::validate::shared_public_http_client().map_err(|error| error.to_string())?;
    let base = instance.base.as_str().trim_end_matches('/');
    let url = format!("{base}/api/v1/accounts/verify_credentials");
    let response = http
        .get(url)
        .bearer_auth(token)
        .timeout(VERIFY_TIMEOUT)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);
    let body = read_reqwest_body(response).await?;
    Ok(UpstreamResponse {
        status,
        body,
        set_cookie: None,
        content_type,
    })
}

async fn read_reqwest_body(mut response: reqwest::Response) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        if out.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err("upstream response exceeded size limit".to_owned());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

async fn send_upstream(
    target: &UpstreamTarget,
    method: Method,
    path_and_query: &str,
    aio_cookie: Option<&str>,
    bearer: Option<&str>,
    body: Option<&[u8]>,
    timeout: Duration,
) -> Result<UpstreamResponse, String> {
    match target {
        UpstreamTarget::Http(base) => {
            let client = reqwest::Client::builder()
                .timeout(timeout)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|error| error.to_string())?;
            let url = format!("{base}{path_and_query}");
            let mut req = client.request(method, url);
            if let Some(cookie) = aio_cookie {
                req = req.header(header::COOKIE, format!("{AIO_COOKIE}={cookie}"));
            }
            if let Some(token) = bearer {
                req = req.bearer_auth(token);
            }
            if let Some(bytes) = body {
                req = req
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(bytes.to_vec());
            }
            let response = req.send().await.map_err(|error| error.to_string())?;
            let status = response.status();
            let set_cookie = response
                .headers()
                .get_all(header::SET_COOKIE)
                .iter()
                .filter_map(|v| v.to_str().ok())
                .find(|v| is_aio_set_cookie(v))
                .map(ToOwned::to_owned);
            let content_type = response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(ToOwned::to_owned);
            let body = read_reqwest_body(response).await?;
            Ok(UpstreamResponse {
                status,
                body,
                set_cookie,
                content_type,
            })
        }
        UpstreamTarget::Unix(path) => {
            unix_http_request(
                path,
                method,
                path_and_query,
                aio_cookie,
                bearer,
                body,
                timeout,
            )
            .await
        }
    }
}

#[cfg(unix)]
async fn unix_http_request(
    socket_path: &std::path::Path,
    method: Method,
    path_and_query: &str,
    aio_cookie: Option<&str>,
    bearer: Option<&str>,
    body: Option<&[u8]>,
    timeout: Duration,
) -> Result<UpstreamResponse, String> {
    tokio::time::timeout(timeout, async {
        let stream = tokio::net::UnixStream::connect(socket_path)
            .await
            .map_err(|error| format!("could not connect to unix socket: {error}"))?;

        let mut req = format!(
            "{} {path_and_query} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n",
            method.as_str()
        );
        if let Some(cookie) = aio_cookie {
            req.push_str(&format!("Cookie: {AIO_COOKIE}={cookie}\r\n"));
        }
        if let Some(token) = bearer {
            req.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        if let Some(bytes) = body {
            req.push_str("Content-Type: application/json\r\n");
            req.push_str(&format!("Content-Length: {}\r\n", bytes.len()));
        }
        req.push_str("\r\n");

        let mut wire = req.into_bytes();
        if let Some(bytes) = body {
            wire.extend_from_slice(bytes);
        }
        write_all_unix(&stream, &wire).await?;
        let raw = read_all_unix(&stream, MAX_HEADER_BYTES + MAX_RESPONSE_BYTES).await?;
        parse_http_response(&raw)
    })
    .await
    .map_err(|_| "upstream unix request timed out".to_owned())?
}

#[cfg(not(unix))]
async fn unix_http_request(
    _socket_path: &std::path::Path,
    _method: Method,
    _path_and_query: &str,
    _aio_cookie: Option<&str>,
    _bearer: Option<&str>,
    _body: Option<&[u8]>,
    _timeout: Duration,
) -> Result<UpstreamResponse, String> {
    Err("unix sockets are not supported on this platform".to_owned())
}

#[cfg(unix)]
async fn write_all_unix(stream: &tokio::net::UnixStream, mut buf: &[u8]) -> Result<(), String> {
    while !buf.is_empty() {
        stream
            .writable()
            .await
            .map_err(|error| format!("unix socket write wait failed: {error}"))?;
        match stream.try_write(buf) {
            Ok(0) => return Err("unix socket closed during write".to_owned()),
            Ok(n) => buf = &buf[n..],
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(err) => return Err(format!("unix socket write failed: {err}")),
        }
    }
    Ok(())
}

#[cfg(unix)]
async fn read_all_unix(
    stream: &tokio::net::UnixStream,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        stream
            .readable()
            .await
            .map_err(|error| format!("unix socket read wait failed: {error}"))?;
        match stream.try_read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if out.len().saturating_add(n) > max_bytes {
                    return Err("upstream response exceeded size limit".to_owned());
                }
                out.extend_from_slice(&chunk[..n]);
                if response_complete(&out) {
                    break;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(err) => return Err(format!("unix socket read failed: {err}")),
        }
    }
    Ok(out)
}

#[cfg(unix)]
fn response_complete(raw: &[u8]) -> bool {
    let Some((header_bytes, body_offset)) = split_headers(raw) else {
        return false;
    };
    let Ok(header_str) = std::str::from_utf8(header_bytes) else {
        return false;
    };
    let body = &raw[body_offset..];
    for line in header_str.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                if let Ok(len) = v.trim().parse::<usize>() {
                    return body.len() >= len;
                }
            } else if k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
            {
                return body.ends_with(b"\r\n0\r\n\r\n") || body == b"0\r\n\r\n";
            }
        }
    }
    false
}

#[cfg(unix)]
fn split_headers(raw: &[u8]) -> Option<(&[u8], usize)> {
    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((&raw[..pos], pos + 4));
    }
    if let Some(pos) = raw.windows(2).position(|w| w == b"\n\n") {
        return Some((&raw[..pos], pos + 2));
    }
    None
}

#[cfg(unix)]
fn parse_http_response(raw: &[u8]) -> Result<UpstreamResponse, String> {
    let (header_bytes, body_offset) =
        split_headers(raw).ok_or_else(|| "malformed HTTP response from unix socket".to_owned())?;
    let header_str = std::str::from_utf8(header_bytes)
        .map_err(|_| "non-UTF-8 HTTP headers from unix socket".to_owned())?;
    let mut lines = header_str.lines();
    let status_line = lines
        .next()
        .ok_or_else(|| "empty HTTP response from unix socket".to_owned())?;
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("invalid HTTP status line: {status_line}"))?;
    let status =
        StatusCode::from_u16(code).map_err(|_| format!("invalid HTTP status code: {code}"))?;

    let mut set_cookie = None;
    let mut content_type = None;
    let mut content_length = None;
    let mut chunked = false;

    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        if name.eq_ignore_ascii_case("set-cookie") && is_aio_set_cookie(value) {
            set_cookie = Some(value.to_owned());
        } else if name.eq_ignore_ascii_case("content-type") {
            content_type = Some(value.to_owned());
        } else if name.eq_ignore_ascii_case("content-length") {
            content_length = value.parse::<usize>().ok();
        } else if name.eq_ignore_ascii_case("transfer-encoding")
            && value.to_ascii_lowercase().contains("chunked")
        {
            chunked = true;
        }
    }

    let raw_body = &raw[body_offset..];
    let body = if chunked {
        decode_chunked(raw_body)?
    } else if let Some(len) = content_length {
        raw_body[..len.min(raw_body.len())].to_vec()
    } else {
        raw_body.to_vec()
    };

    Ok(UpstreamResponse {
        status,
        body,
        set_cookie,
        content_type,
    })
}

#[cfg(unix)]
fn decode_chunked(mut input: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let line_end = input
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| "truncated chunked response".to_owned())?;
        let line = std::str::from_utf8(&input[..line_end])
            .map_err(|_| "invalid chunk size encoding".to_owned())?;
        let size_hex = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|_| format!("invalid chunk size: {size_hex}"))?;
        input = &input[line_end + 2..];
        if size == 0 {
            break;
        }
        if input.len() < size {
            return Err("truncated chunk body".to_owned());
        }
        if out.len().saturating_add(size) > MAX_RESPONSE_BYTES {
            return Err("chunked response exceeded size limit".to_owned());
        }
        out.extend_from_slice(&input[..size]);
        input = &input[size..];
        if input.starts_with(b"\r\n") {
            input = &input[2..];
        }
    }
    Ok(out)
}

fn build_proxy_response(upstream: UpstreamResponse, https: bool) -> Response {
    let mut response = Response::builder()
        .status(upstream.status)
        .header(
            header::CONTENT_TYPE,
            upstream
                .content_type
                .as_deref()
                .unwrap_or("application/json"),
        )
        .body(axum::body::Body::from(upstream.body))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());

    if let Some(raw_cookie) = upstream.set_cookie.as_deref()
        && let Some(rewritten) = rewrite_set_cookie(raw_cookie, https)
        && let Ok(header_val) = HeaderValue::from_str(&rewritten)
    {
        response
            .headers_mut()
            .insert(header::SET_COOKIE, header_val);
    }
    response
}

async fn ensure_aio_healthy(app: &App, target: &UpstreamTarget) -> bool {
    if app.aio_probe.seen_healthy() {
        return true;
    }
    if app.aio_probe.cached_negative() {
        return false;
    }
    let healthy = match send_upstream(
        target,
        Method::GET,
        "/api/health",
        None,
        None,
        None,
        PROBE_TIMEOUT,
    )
    .await
    {
        Ok(resp) => {
            resp.status == StatusCode::OK
                && serde_json::from_slice::<Value>(&resp.body)
                    .ok()
                    .and_then(|v| v.get("ok").and_then(Value::as_bool))
                    == Some(true)
        }
        Err(error) => {
            tracing::debug!(%error, "AIO health probe failed");
            false
        }
    };
    if healthy {
        app.aio_probe.record_healthy();
    } else {
        app.aio_probe.record_unhealthy();
    }
    healthy
}

/// `GET /api/admin/aio/status`
pub async fn status(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if app.aio_url.is_none() {
        return Json(json!({ "enabled": false })).into_response();
    }
    let target = match authorize(&app, &headers).await {
        Ok(target) => target,
        Err(response) => return response,
    };
    if !ensure_aio_healthy(&app, &target).await {
        return Json(json!({ "enabled": false })).into_response();
    }
    let aio_cookie = extract_aio_cookie(&headers);
    let upstream = match send_upstream(
        &target,
        Method::GET,
        "/api/status",
        aio_cookie.as_deref(),
        None,
        None,
        DEFAULT_TIMEOUT,
    )
    .await
    {
        Ok(upstream) => upstream,
        Err(error) => {
            tracing::warn!(%error, "AIO status request failed");
            return json_error(
                StatusCode::BAD_GATEWAY,
                &format!("AIO unreachable: {error}"),
            );
        }
    };

    if upstream.status == StatusCode::UNAUTHORIZED {
        return Json(json!({ "enabled": true, "locked": true })).into_response();
    }
    if upstream.status.is_success()
        && let Ok(mut value) = serde_json::from_slice::<Value>(&upstream.body)
        && let Some(object) = value.as_object_mut()
    {
        object.insert("enabled".to_owned(), Value::Bool(true));
        let mut response = (upstream.status, Json(value)).into_response();
        if let Some(raw_cookie) = upstream.set_cookie.as_deref()
            && let Some(rewritten) = rewrite_set_cookie(raw_cookie, is_https_request(&headers))
            && let Ok(header_val) = HeaderValue::from_str(&rewritten)
        {
            response
                .headers_mut()
                .insert(header::SET_COOKIE, header_val);
        }
        return response;
    }

    build_proxy_response(upstream, is_https_request(&headers))
}

/// `POST /api/admin/aio/unlock`
pub async fn unlock(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Response {
    proxy_post(&app, &headers, "/api/unlock", body, DEFAULT_TIMEOUT).await
}

/// `POST /api/admin/aio/lock`
pub async fn lock(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    proxy_post(&app, &headers, "/api/lock", Bytes::new(), DEFAULT_TIMEOUT).await
}

/// `POST /api/admin/aio/config`
pub async fn config(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Response {
    proxy_post(&app, &headers, "/api/config", body, DEFAULT_TIMEOUT).await
}

/// `POST /api/admin/aio/preflight`
pub async fn preflight(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Response {
    proxy_post(&app, &headers, "/api/preflight", body, DEFAULT_TIMEOUT).await
}

/// `POST /api/admin/aio/stack/{action}` (`start` | `stop` | `update`)
pub async fn stack_action(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(action): Path<String>,
) -> Response {
    let target = match authorize(&app, &headers).await {
        Ok(target) => target,
        Err(response) => return response,
    };
    if !matches!(action.as_str(), "start" | "stop" | "update") {
        return json_error(
            StatusCode::BAD_REQUEST,
            "Invalid stack action. Expected start, stop, or update.",
        );
    }
    let path = format!("/api/stack/{action}");
    forward_authorized(&target, &headers, Method::POST, &path, None, STACK_TIMEOUT).await
}

/// `POST /api/admin/aio/master/{action}` (`restart` | `update`)
pub async fn master_action(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(action): Path<String>,
) -> Response {
    let target = match authorize(&app, &headers).await {
        Ok(target) => target,
        Err(response) => return response,
    };
    if !matches!(action.as_str(), "restart" | "update") {
        return json_error(
            StatusCode::BAD_REQUEST,
            "Invalid master action. Expected restart or update.",
        );
    }
    let path = format!("/api/master/{action}");
    forward_authorized(&target, &headers, Method::POST, &path, None, MASTER_TIMEOUT).await
}

/// `GET /api/admin/aio/logs/{role}`
pub async fn logs(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(role): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let target = match authorize(&app, &headers).await {
        Ok(target) => target,
        Err(response) => return response,
    };
    if !valid_role(&role) {
        return json_error(StatusCode::BAD_REQUEST, "Invalid service role.");
    }
    let path = match query.get("tail").and_then(|v| v.trim().parse::<u32>().ok()) {
        Some(tail) => format!("/api/logs/{role}?tail={tail}"),
        None => format!("/api/logs/{role}"),
    };
    forward_authorized(&target, &headers, Method::GET, &path, None, DEFAULT_TIMEOUT).await
}

async fn proxy_post(
    app: &App,
    headers: &HeaderMap,
    path: &str,
    body: Bytes,
    timeout: Duration,
) -> Response {
    let target = match authorize(app, headers).await {
        Ok(target) => target,
        Err(response) => return response,
    };
    if body.len() > MAX_REQUEST_BYTES {
        return json_error(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large.");
    }
    let payload = (!body.is_empty()).then_some(body.as_ref());
    forward_authorized(&target, headers, Method::POST, path, payload, timeout).await
}

async fn forward_authorized(
    target: &UpstreamTarget,
    headers: &HeaderMap,
    method: Method,
    path_and_query: &str,
    body: Option<&[u8]>,
    timeout: Duration,
) -> Response {
    let aio_cookie = extract_aio_cookie(headers);
    match send_upstream(
        target,
        method,
        path_and_query,
        aio_cookie.as_deref(),
        None,
        body,
        timeout,
    )
    .await
    {
        Ok(upstream) => build_proxy_response(upstream, is_https_request(headers)),
        Err(error) => {
            tracing::warn!(%error, path = %path_and_query, "AIO bridge request failed");
            json_error(
                StatusCode::BAD_GATEWAY,
                &format!("AIO unreachable: {error}"),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use axum::Router;
    use axum::body::to_bytes;
    use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
    use axum::routing::{get, post};
    use nodus_ui::session_style::SessionStyle;
    use serde_json::{Value, json};

    use super::*;
    use crate::document::Assets;
    use crate::protocol::Protocol;
    use crate::session::{COOKIE, Session, Sessions};

    fn make_app(aio_url: Option<String>, hydrate_url: Option<String>) -> (Arc<App>, String) {
        let sessions = Arc::new(Sessions::load(None));
        let sid = sessions.insert(Session {
            host: "instance.test".to_owned(),
            token: "test-token".to_owned(),
            account_id: "1".to_owned(),
            acct: "admin@instance.test".to_owned(),
            protocol: Protocol::Nodus,
            display_name: "Admin".to_owned(),
            avatar: String::new(),
            admin: Some(true),
            style: Some(SessionStyle::default()),
        });
        let app = Arc::new(App {
            sessions,
            assets: std::sync::RwLock::new(Assets {
                script: "/nodus-web.js".to_owned(),
                wasm: "/nodus-web_bg.wasm".to_owned(),
                stylesheet: None,
                stylesheet_css: None,
            }),
            dist: PathBuf::from("/nonexistent"),
            aio_url,
            aio_probe: AioProbeState::new(),
            hydrate_url,
        });
        (app, sid)
    }

    fn session_headers(sid: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_str(&format!("{COOKIE}={sid}")).unwrap(),
        );
        headers
    }

    async fn read_json(response: Response) -> (StatusCode, Value) {
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, value)
    }

    async fn spawn_http(router: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn disabled_status_returns_enabled_false_and_other_routes_return_404() {
        let (app, sid) = make_app(None, None);
        let headers = session_headers(&sid);

        let (code, body) = read_json(status(State(Arc::clone(&app)), headers.clone()).await).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(body, json!({ "enabled": false }));

        for resp in [
            unlock(
                State(Arc::clone(&app)),
                headers.clone(),
                Bytes::from_static(b"{}"),
            )
            .await,
            lock(State(Arc::clone(&app)), headers.clone()).await,
            config(
                State(Arc::clone(&app)),
                headers.clone(),
                Bytes::from_static(b"{}"),
            )
            .await,
            preflight(
                State(Arc::clone(&app)),
                headers.clone(),
                Bytes::from_static(b"{}"),
            )
            .await,
            stack_action(
                State(Arc::clone(&app)),
                headers.clone(),
                Path("start".to_owned()),
            )
            .await,
            master_action(
                State(Arc::clone(&app)),
                headers.clone(),
                Path("restart".to_owned()),
            )
            .await,
            logs(
                State(Arc::clone(&app)),
                headers,
                Path("api".to_owned()),
                Query(HashMap::new()),
            )
            .await,
        ] {
            assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        }
    }

    #[tokio::test]
    async fn unauthenticated_requests_return_401_when_enabled() {
        let (app, _) = make_app(Some("http://127.0.0.1:1".to_owned()), None);
        let empty = HeaderMap::new();

        for resp in [
            status(State(Arc::clone(&app)), empty.clone()).await,
            unlock(
                State(Arc::clone(&app)),
                empty.clone(),
                Bytes::from_static(b"{}"),
            )
            .await,
            lock(State(Arc::clone(&app)), empty.clone()).await,
            config(
                State(Arc::clone(&app)),
                empty.clone(),
                Bytes::from_static(b"{}"),
            )
            .await,
            stack_action(
                State(Arc::clone(&app)),
                empty.clone(),
                Path("start".to_owned()),
            )
            .await,
            master_action(
                State(Arc::clone(&app)),
                empty.clone(),
                Path("restart".to_owned()),
            )
            .await,
            logs(
                State(Arc::clone(&app)),
                empty,
                Path("api".to_owned()),
                Query(HashMap::new()),
            )
            .await,
        ] {
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        }
    }

    #[tokio::test]
    async fn non_admin_requests_return_403_when_enabled() {
        let hydrate = spawn_http(Router::new().route(
            "/api/v1/accounts/verify_credentials",
            get(|| async {
                Json(json!({
                    "id": "2",
                    "staff_role": "moderator",
                    "role": { "name": "Moderator" }
                }))
            }),
        ))
        .await;
        let (app, sid) = make_app(Some("http://127.0.0.1:1".to_owned()), Some(hydrate));
        let headers = session_headers(&sid);

        assert_eq!(
            status(State(Arc::clone(&app)), headers.clone())
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            stack_action(State(app), headers, Path("start".to_owned()))
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn invalid_stack_and_master_actions_return_400() {
        let hydrate = spawn_http(Router::new().route(
            "/api/v1/accounts/verify_credentials",
            get(|| async {
                Json(json!({
                    "id": "1",
                    "staff_role": "admin",
                    "role": { "name": "Admin" }
                }))
            }),
        ))
        .await;
        let (app, sid) = make_app(Some("http://127.0.0.1:1".to_owned()), Some(hydrate));
        let headers = session_headers(&sid);

        let (stack_code, _) = read_json(
            stack_action(
                State(Arc::clone(&app)),
                headers.clone(),
                Path("destroy".to_owned()),
            )
            .await,
        )
        .await;
        assert_eq!(stack_code, StatusCode::BAD_REQUEST);

        let (master_code, _) =
            read_json(master_action(State(app), headers, Path("stop".to_owned())).await).await;
        assert_eq!(master_code, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn status_401_becomes_enabled_locked_and_unlock_rewrites_cookie() {
        let hydrate = spawn_http(Router::new().route(
            "/api/v1/accounts/verify_credentials",
            get(|| async { Json(json!({ "id": "1", "role": { "name": "Admin" } })) }),
        ))
        .await;
        let aio = spawn_http(
            Router::new()
                .route("/api/health", get(|| async { Json(json!({ "ok": true })) }))
                .route(
                    "/api/status",
                    get(|headers: HeaderMap| async move {
                        let has_tok = headers
                            .get(header::COOKIE)
                            .and_then(|v| v.to_str().ok())
                            .is_some_and(|c| c == "nodus_aio_session=abc");
                        if has_tok {
                            (
                                StatusCode::OK,
                                Json(json!({ "locked": false, "stack": "running" })),
                            )
                        } else {
                            (
                                StatusCode::UNAUTHORIZED,
                                Json(json!({ "error": "locked", "locked": true })),
                            )
                        }
                    }),
                )
                .route(
                    "/api/unlock",
                    post(|| async {
                        (
                            [(
                                header::SET_COOKIE,
                                "nodus_aio_session=abc; HttpOnly; SameSite=Strict; Path=/",
                            )],
                            Json(json!({ "ok": true })),
                        )
                    }),
                ),
        )
        .await;

        let (app, sid) = make_app(Some(aio), Some(hydrate));
        let headers = session_headers(&sid);

        let (code, body) = read_json(status(State(Arc::clone(&app)), headers.clone()).await).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(body, json!({ "enabled": true, "locked": true }));

        let unlock_resp = unlock(
            State(Arc::clone(&app)),
            headers.clone(),
            Bytes::from_static(br#"{"passphrase":"pw"}"#),
        )
        .await;
        assert_eq!(unlock_resp.status(), StatusCode::OK);
        let set_cookie = unlock_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(
            set_cookie,
            "nodus_aio_session=abc; HttpOnly; SameSite=Strict; Path=/api/admin/aio"
        );

        let mut unlocked_headers = headers;
        unlocked_headers.insert(
            header::COOKIE,
            HeaderValue::from_str(&format!("{COOKIE}={sid}; nodus_aio_session=abc")).unwrap(),
        );
        let (code, body) = read_json(status(State(app), unlocked_headers).await).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(body["enabled"], true);
        assert_eq!(body["locked"], false);
        assert_eq!(body["stack"], "running");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unix_socket_target_proxies_status_and_query() {
        let dir = std::env::temp_dir().join(format!("nodus-aio-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock_path = dir.join("aio.sock");

        let listener = tokio::net::UnixListener::bind(&sock_path).unwrap();
        let server = Router::new()
            .route("/api/health", get(|| async { Json(json!({ "ok": true })) }))
            .route(
                "/api/status",
                get(|| async { Json(json!({ "locked": false, "stack": "stopped" })) }),
            )
            .route(
                "/api/logs/{role}",
                get(
                    |Path(role): Path<String>, Query(q): Query<HashMap<String, String>>| async move {
                        Json(json!({
                            "role": role,
                            "tail": q.get("tail").cloned().unwrap_or_default(),
                            "logs": "ok\n"
                        }))
                    },
                ),
            );
        tokio::spawn(async move {
            let _ = axum::serve(listener, server).await;
        });

        let hydrate = spawn_http(Router::new().route(
            "/api/v1/accounts/verify_credentials",
            get(|| async { Json(json!({ "id": "1", "staff_role": "admin" })) }),
        ))
        .await;
        let aio_url = format!("unix:{}", sock_path.display());
        let (app, sid) = make_app(Some(aio_url), Some(hydrate));
        let headers = session_headers(&sid);

        let (code, body) = read_json(status(State(Arc::clone(&app)), headers.clone()).await).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(body["enabled"], true);
        assert_eq!(body["stack"], "stopped");

        let mut query = HashMap::new();
        query.insert("tail".to_owned(), "50".to_owned());
        let (code, body) =
            read_json(logs(State(app), headers, Path("api".to_owned()), Query(query)).await).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(body["role"], "api");
        assert_eq!(body["tail"], "50");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rewrite_set_cookie_preserves_max_age_and_secure() {
        assert_eq!(
            rewrite_set_cookie(
                "nodus_aio_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0",
                true
            )
            .as_deref(),
            Some(
                "nodus_aio_session=; HttpOnly; SameSite=Strict; Path=/api/admin/aio; Max-Age=0; Secure"
            )
        );
    }

    #[test]
    fn target_parsing_accepts_http_and_unix() {
        assert_eq!(
            UpstreamTarget::parse("http://127.0.0.1:8088/").unwrap(),
            UpstreamTarget::Http("http://127.0.0.1:8088".to_owned())
        );
        assert_eq!(
            UpstreamTarget::parse("unix:/var/run/app/aio.sock").unwrap(),
            UpstreamTarget::Unix(PathBuf::from("/var/run/app/aio.sock"))
        );
        assert_eq!(
            UpstreamTarget::parse("unix:///var/run/app/aio.sock").unwrap(),
            UpstreamTarget::Unix(PathBuf::from("/var/run/app/aio.sock"))
        );
        assert!(UpstreamTarget::parse("ftp://example.com").is_err());
        assert!(UpstreamTarget::parse("unix:").is_err());
    }

    #[test]
    fn detect_aio_url_handles_disable_explicit_and_socket_default() {
        let missing = std::path::Path::new("/nonexistent/nodus-aio-test.sock");
        for disabled in ["0", "false", "FALSE", "off", "Off", "none", "disabled"] {
            assert_eq!(detect_aio_url_with(Some(disabled), missing), None);
        }
        assert_eq!(
            detect_aio_url_with(Some("  http://127.0.0.1:8088  "), missing).as_deref(),
            Some("http://127.0.0.1:8088")
        );
        assert_eq!(detect_aio_url_with(None, missing), None);
        assert_eq!(detect_aio_url_with(Some("   "), missing), None);

        let dir = std::env::temp_dir().join(format!("nodus-aio-detect-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("aio.sock");
        std::fs::write(&sock, b"").unwrap();
        assert_eq!(
            detect_aio_url_with(None, &sock).as_deref(),
            Some(format!("unix:{}", sock.display()).as_str())
        );
        assert_eq!(
            detect_aio_url_with(Some("off"), &sock),
            None,
            "explicit disable overrides an existing socket"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn status_suppresses_dead_or_non_aio_targets_until_healthy() {
        use std::sync::atomic::AtomicUsize;

        let hydrate = spawn_http(Router::new().route(
            "/api/v1/accounts/verify_credentials",
            get(|| async { Json(json!({ "id": "1", "staff_role": "admin" })) }),
        ))
        .await;

        // Grab an unused local port to simulate a dead upstream.
        let dead_port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let (dead_app, sid) = make_app(
            Some(format!("http://127.0.0.1:{dead_port}")),
            Some(hydrate.clone()),
        );
        let headers = session_headers(&sid);
        let (code, body) =
            read_json(status(State(Arc::clone(&dead_app)), headers.clone()).await).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(body, json!({ "enabled": false }));
        assert!(!dead_app.aio_probe.seen_healthy());

        // Non-AIO server returning 200 without {"ok": true} on /api/health is suppressed
        // and negatively cached for PROBE_NEGATIVE_TTL.
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_for_route = Arc::clone(&hits);
        let non_aio = spawn_http(Router::new().route(
            "/api/health",
            get(move || {
                hits_for_route.fetch_add(1, Ordering::Relaxed);
                async { Json(json!({ "status": "ok" })) }
            }),
        ))
        .await;
        let (non_aio_app, sid) = make_app(Some(non_aio), Some(hydrate.clone()));
        let headers = session_headers(&sid);
        let (code, body) =
            read_json(status(State(Arc::clone(&non_aio_app)), headers.clone()).await).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(body, json!({ "enabled": false }));
        let (code, body) =
            read_json(status(State(Arc::clone(&non_aio_app)), headers.clone()).await).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(body, json!({ "enabled": false }));
        assert_eq!(hits.load(Ordering::Relaxed), 1);

        // Once /api/health reports {"ok": true}, status reports enabled: true and latches
        // seen_healthy so subsequent outages still surface instead of flipping to false.
        let health_ok = Arc::new(AtomicBool::new(true));
        let health_ok_route = Arc::clone(&health_ok);
        let status_ok = Arc::new(AtomicBool::new(true));
        let status_ok_route = Arc::clone(&status_ok);
        let aio = spawn_http(
            Router::new()
                .route(
                    "/api/health",
                    get(move || {
                        let ok = health_ok_route.load(Ordering::Relaxed);
                        async move {
                            if ok {
                                (StatusCode::OK, Json(json!({ "ok": true })))
                            } else {
                                (
                                    StatusCode::SERVICE_UNAVAILABLE,
                                    Json(json!({ "ok": false })),
                                )
                            }
                        }
                    }),
                )
                .route(
                    "/api/status",
                    get(move || {
                        let ok = status_ok_route.load(Ordering::Relaxed);
                        async move {
                            if ok {
                                (
                                    StatusCode::UNAUTHORIZED,
                                    Json(json!({ "error": "locked", "locked": true })),
                                )
                            } else {
                                (
                                    StatusCode::BAD_GATEWAY,
                                    Json(json!({ "error": "restarting" })),
                                )
                            }
                        }
                    }),
                ),
        )
        .await;
        let (ok_app, sid) = make_app(Some(aio), Some(hydrate));
        let headers = session_headers(&sid);
        let (code, body) =
            read_json(status(State(Arc::clone(&ok_app)), headers.clone()).await).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(body, json!({ "enabled": true, "locked": true }));
        assert!(ok_app.aio_probe.seen_healthy());

        health_ok.store(false, Ordering::Relaxed);
        status_ok.store(false, Ordering::Relaxed);
        let (code, _) = read_json(status(State(ok_app), headers).await).await;
        assert_eq!(code, StatusCode::BAD_GATEWAY);
    }
}
