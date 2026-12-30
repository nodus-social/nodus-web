//! Admin-gated Nodus All-in-One orchestrator panel (`/admin/aio`).
//!
//! Talks exclusively to the same-origin `/api/admin/aio/*` bridge hosted by
//! `nodus-web-server`, which enforces both the `nodus-web` admin session gate
//! and the `nodus_aio_session` passphrase cookie (`INV-HOST-01`).

use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;

use crate::state::alive::Alive;

const LOG_ROLES: [&str; 9] = [
    "postgres", "api", "media", "feed", "scan", "prune", "calc", "web", "caddy",
];
const SSL_MODES: [&str; 6] = [
    "disable",
    "allow",
    "prefer",
    "require",
    "verify-ca",
    "verify-full",
];

fn default_true() -> bool {
    true
}

fn default_pg_port() -> u16 {
    5432
}

fn default_pg_db() -> String {
    "nodus".to_owned()
}

fn default_pg_user() -> String {
    "nodus".to_owned()
}

fn default_pg_ssl() -> String {
    "prefer".to_owned()
}

const POLL_INTERVAL_MS: u32 = 2_000;
const POLL_MAX_ATTEMPTS: usize = 90;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
struct ServiceConfig {
    #[serde(default = "default_true")]
    managed: bool,
    external_url: String,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            managed: true,
            external_url: String::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(default)]
struct ServicesConfig {
    postgres: ServiceConfig,
    api: ServiceConfig,
    media: ServiceConfig,
    feed: ServiceConfig,
    scan: ServiceConfig,
    prune: ServiceConfig,
    calc: ServiceConfig,
    web: ServiceConfig,
    caddy: ServiceConfig,
}

impl ServicesConfig {
    fn get(&self, role: &str) -> &ServiceConfig {
        match role {
            "postgres" => &self.postgres,
            "api" => &self.api,
            "media" => &self.media,
            "feed" => &self.feed,
            "scan" => &self.scan,
            "prune" => &self.prune,
            "calc" => &self.calc,
            "web" => &self.web,
            "caddy" => &self.caddy,
            _ => &self.api,
        }
    }

    fn get_mut(&mut self, role: &str) -> Option<&mut ServiceConfig> {
        match role {
            "postgres" => Some(&mut self.postgres),
            "api" => Some(&mut self.api),
            "media" => Some(&mut self.media),
            "feed" => Some(&mut self.feed),
            "scan" => Some(&mut self.scan),
            "prune" => Some(&mut self.prune),
            "calc" => Some(&mut self.calc),
            "web" => Some(&mut self.web),
            "caddy" => Some(&mut self.caddy),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
struct ExternalPostgresView {
    host: String,
    #[serde(default = "default_pg_port")]
    port: u16,
    #[serde(default = "default_pg_db")]
    database: String,
    #[serde(default = "default_pg_user")]
    username: String,
    password_set: bool,
    #[serde(default = "default_pg_ssl")]
    ssl_mode: String,
}

#[derive(Debug, Clone, Serialize)]
struct ExternalPostgresForm {
    host: String,
    port: u16,
    database: String,
    username: String,
    password: String,
    ssl_mode: String,
}

impl Default for ExternalPostgresForm {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: default_pg_port(),
            database: default_pg_db(),
            username: default_pg_user(),
            password: String::new(),
            ssl_mode: default_pg_ssl(),
        }
    }
}

impl From<&ExternalPostgresView> for ExternalPostgresForm {
    fn from(view: &ExternalPostgresView) -> Self {
        Self {
            host: view.host.clone(),
            port: if view.port == 0 {
                default_pg_port()
            } else {
                view.port
            },
            database: if view.database.is_empty() {
                default_pg_db()
            } else {
                view.database.clone()
            },
            username: if view.username.is_empty() {
                default_pg_user()
            } else {
                view.username.clone()
            },
            password: String::new(),
            ssl_mode: if view.ssl_mode.is_empty() {
                default_pg_ssl()
            } else {
                view.ssl_mode.clone()
            },
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
struct ServiceSummary {
    #[serde(default)]
    role: String,
    #[serde(default = "default_true")]
    managed: bool,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    target: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct PreflightReport {
    #[serde(default)]
    ready: bool,
    #[serde(default)]
    blocking_errors: Vec<String>,
    #[serde(default)]
    warnings: Vec<String>,
    #[serde(default)]
    checks: Vec<ServiceCheck>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct ServiceCheck {
    #[serde(default)]
    role: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    detected_type: Option<String>,
    #[serde(default)]
    detail: String,
    #[serde(default)]
    latency_ms: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct StatusResponse {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    locked: bool,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    config: Option<ConfigView>,
    #[serde(default)]
    services: Vec<ServiceSummary>,
    #[serde(default)]
    containers: Vec<ContainerInfo>,
    #[serde(default)]
    stack: Option<String>,
    #[serde(default)]
    stack_revision: Option<String>,
    #[serde(default)]
    outdated_stack: bool,
    #[serde(default)]
    docker_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct ContainerInfo {
    #[serde(default)]
    name: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    image: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    health: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct ConfigView {
    #[serde(default)]
    domain: String,
    #[serde(default)]
    base_url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    contact_email: String,
    #[serde(default)]
    auth_secure_cookies: bool,
    #[serde(default)]
    bootstrap_email: String,
    #[serde(default)]
    bootstrap_username: String,
    #[serde(default)]
    bootstrap_password_set: bool,
    #[serde(default)]
    tls_mode: String,
    #[serde(default)]
    http_port: u16,
    #[serde(default)]
    https_port: u16,
    #[serde(default)]
    image_tag: String,
    #[serde(default)]
    backend_image: String,
    #[serde(default)]
    web_image: String,
    #[serde(default)]
    postgres_image: String,
    #[serde(default)]
    auto_create_volumes: bool,
    #[serde(default)]
    allow_master_self_update: bool,
    #[serde(default)]
    master_image: String,
    #[serde(default)]
    master_image_tag: String,
    #[serde(default)]
    state_volume: String,
    #[serde(default)]
    sockets_volume: String,
    #[serde(default)]
    caddy_volume: String,
    #[serde(default)]
    data_volume: String,
    #[serde(default)]
    postgres_volume: String,
    #[serde(default)]
    caddy_data_volume: String,
    #[serde(default)]
    services: ServicesConfig,
    #[serde(default)]
    external_postgres: ExternalPostgresView,
}

#[derive(Debug, Clone, Serialize, Default)]
struct ConfigForm {
    domain: String,
    base_url: String,
    title: String,
    description: String,
    contact_email: String,
    auth_secure_cookies: bool,
    bootstrap_email: String,
    bootstrap_username: String,
    bootstrap_password: String,
    tls_mode: String,
    http_port: u16,
    https_port: u16,
    image_tag: String,
    backend_image: String,
    web_image: String,
    postgres_image: String,
    auto_create_volumes: bool,
    allow_master_self_update: bool,
    master_image: String,
    master_image_tag: String,
    state_volume: String,
    sockets_volume: String,
    caddy_volume: String,
    data_volume: String,
    postgres_volume: String,
    caddy_data_volume: String,
    services: ServicesConfig,
    external_postgres: ExternalPostgresForm,
}

impl From<&ConfigView> for ConfigForm {
    fn from(view: &ConfigView) -> Self {
        Self {
            domain: view.domain.clone(),
            base_url: view.base_url.clone(),
            title: view.title.clone(),
            description: view.description.clone(),
            contact_email: view.contact_email.clone(),
            auth_secure_cookies: view.auth_secure_cookies,
            bootstrap_email: view.bootstrap_email.clone(),
            bootstrap_username: view.bootstrap_username.clone(),
            bootstrap_password: String::new(),
            tls_mode: if view.tls_mode.is_empty() {
                "http".to_owned()
            } else {
                view.tls_mode.clone()
            },
            http_port: view.http_port,
            https_port: view.https_port,
            image_tag: view.image_tag.clone(),
            backend_image: view.backend_image.clone(),
            web_image: view.web_image.clone(),
            postgres_image: view.postgres_image.clone(),
            auto_create_volumes: view.auto_create_volumes,
            allow_master_self_update: view.allow_master_self_update,
            master_image: view.master_image.clone(),
            master_image_tag: view.master_image_tag.clone(),
            state_volume: view.state_volume.clone(),
            sockets_volume: view.sockets_volume.clone(),
            caddy_volume: view.caddy_volume.clone(),
            data_volume: view.data_volume.clone(),
            postgres_volume: view.postgres_volume.clone(),
            caddy_data_volume: view.caddy_data_volume.clone(),
            services: view.services.clone(),
            external_postgres: ExternalPostgresForm::from(&view.external_postgres),
        }
    }
}

#[derive(Debug, Deserialize)]
struct LogsResponse {
    #[serde(default)]
    logs: String,
}

#[derive(Debug, Deserialize)]
struct ErrorResponse {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    preflight: Option<PreflightReport>,
}

enum ApiError {
    Forbidden(String),
    Preflight(String, PreflightReport),
    Message(String),
}

async fn api_request(
    method: &str,
    url: &str,
    json_body: Option<String>,
) -> Result<(u16, String), String> {
    let window = web_sys::window().ok_or_else(|| "Browser window unavailable.".to_owned())?;
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    if let Some(body) = json_body.as_deref() {
        init.set_body(&wasm_bindgen::JsValue::from_str(body));
    }
    let request = web_sys::Request::new_with_str_and_init(url, &init)
        .map_err(|error| format!("Could not build request: {error:?}"))?;
    if json_body.is_some() {
        let _ = request.headers().set("content-type", "application/json");
    }
    let raw = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|error| format!("Network request failed: {error:?}"))?;
    let response: web_sys::Response = raw
        .dyn_into()
        .map_err(|_| "Unexpected response object.".to_owned())?;
    let status = response.status();
    let text_promise = response
        .text()
        .map_err(|error| format!("Could not read response body: {error:?}"))?;
    let text = wasm_bindgen_futures::JsFuture::from(text_promise)
        .await
        .map_err(|error| format!("Could not decode response body: {error:?}"))?
        .as_string()
        .unwrap_or_default();
    Ok((status, text))
}

fn error_message(status: u16, body: &str) -> ApiError {
    let parsed = serde_json::from_str::<ErrorResponse>(body).ok();
    let msg = parsed
        .as_ref()
        .and_then(|resp| resp.error.as_deref())
        .filter(|msg| !msg.trim().is_empty())
        .map_or_else(|| format!("Request failed ({status})."), str::to_owned);
    if status == 403 {
        ApiError::Forbidden(msg)
    } else if let Some(report) = parsed.and_then(|resp| resp.preflight) {
        ApiError::Preflight(msg, report)
    } else {
        ApiError::Message(msg)
    }
}

fn role_url_placeholder(role: &str) -> &'static str {
    match role {
        "api" => "10.0.1.18:3001 or http://10.0.1.18:3001",
        "media" => "10.0.1.18:3003 or http://10.0.1.18:3003",
        "feed" => "10.0.1.18:3002 or http://10.0.1.18:3002",
        "web" => "10.0.1.18:3000 or http://10.0.1.18:3000",
        "scan" | "prune" | "calc" => "Optional telemetry host:port",
        "caddy" => "Optional ingress URL or host:port",
        _ => "",
    }
}

fn check_badge_class(status: &str) -> &'static str {
    match status {
        "ok" => "badge badge-success badge-sm",
        "warning" => "badge badge-warning badge-sm",
        "error" => "badge badge-error badge-sm",
        "managed" => "badge badge-info badge-sm",
        _ => "badge badge-ghost badge-sm",
    }
}

/// Probes whether this server is managed by Nodus AIO (`GET /api/admin/aio/status`).
pub(super) async fn probe_enabled() -> bool {
    matches!(fetch_status().await, Ok(resp) if resp.enabled)
}

async fn fetch_status() -> Result<StatusResponse, ApiError> {
    let (code, body) = api_request("GET", "/api/admin/aio/status", None)
        .await
        .map_err(ApiError::Message)?;
    if !(200..300).contains(&code) {
        return Err(error_message(code, &body));
    }
    serde_json::from_str::<StatusResponse>(&body)
        .map_err(|error| ApiError::Message(format!("Unreadable status response: {error}")))
}

async fn fetch_logs(role: &str, tail: u32) -> Result<String, ApiError> {
    let url = format!("/api/admin/aio/logs/{role}?tail={tail}");
    let (code, body) = api_request("GET", &url, None)
        .await
        .map_err(ApiError::Message)?;
    if !(200..300).contains(&code) {
        return Err(error_message(code, &body));
    }
    serde_json::from_str::<LogsResponse>(&body)
        .map(|resp| resp.logs)
        .map_err(|error| ApiError::Message(format!("Unreadable logs response: {error}")))
}

async fn post_json(url: &str, payload: Option<String>) -> Result<String, ApiError> {
    let (code, body) = api_request("POST", url, payload)
        .await
        .map_err(ApiError::Message)?;
    if !(200..300).contains(&code) {
        return Err(error_message(code, &body));
    }
    Ok(body)
}

fn state_badge_class(state: &str) -> &'static str {
    match state {
        "running" => "badge badge-success badge-sm",
        "stopped" | "exited" => "badge badge-warning badge-sm",
        "absent" | "dead" => "badge badge-error badge-sm",
        _ => "badge badge-ghost badge-sm",
    }
}

fn parse_port(raw: &str, fallback: u16) -> u16 {
    raw.trim()
        .parse::<u16>()
        .ok()
        .filter(|p| *p > 0)
        .unwrap_or(fallback)
}

/// Admin-gated AIO orchestrator management screen rendered at `/admin/aio`.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "single cohesive admin panel sharing status, logs, config, and master controls"
)]
pub fn AioPanel(#[prop(optional_no_strip)] administrator: Option<Signal<bool>>) -> impl IntoView {
    let alive = Alive::new();
    let (status, set_status) = signal(None::<StatusResponse>);
    let (forbidden, set_forbidden) = signal(None::<String>);
    let (error, set_error) = signal(None::<String>);
    let (notice, set_notice) = signal(None::<String>);
    let (busy, set_busy) = signal(false);
    let (passphrase, set_passphrase) = signal(String::new());
    let (reunlock_prompt, set_reunlock_prompt) = signal(false);

    let (form, set_form) = signal(ConfigForm::default());
    let (bootstrap_pw_set, set_bootstrap_pw_set) = signal(false);
    let (ext_pg_pw_set, set_ext_pg_pw_set) = signal(false);
    let (preflight_report, set_preflight_report) = signal(None::<PreflightReport>);
    let (log_role, set_log_role) = signal("api".to_owned());
    let (log_tail, set_log_tail) = signal("200".to_owned());
    let (log_text, set_log_text) = signal(String::new());
    let (polling_master, set_polling_master) = signal(false);

    let is_admin = Signal::derive(move || administrator.is_none_or(|flag| flag.get()));

    let apply_status = move |next: StatusResponse| {
        if let Some(cfg) = next.config.as_ref() {
            set_bootstrap_pw_set.set(cfg.bootstrap_password_set);
            set_ext_pg_pw_set.set(cfg.external_postgres.password_set);
            set_form.set(ConfigForm::from(cfg));
        }
        set_status.set(Some(next));
        set_forbidden.set(None);
    };

    let refresh = move || {
        spawn_local(async move {
            match fetch_status().await {
                Ok(next) => alive.if_alive(|| {
                    set_error.set(None);
                    apply_status(next);
                }),
                Err(ApiError::Forbidden(msg)) => alive.if_alive(|| set_forbidden.set(Some(msg))),
                Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                    set_preflight_report.set(Some(report));
                    set_error.set(Some(msg));
                }),
                Err(ApiError::Message(msg)) => alive.if_alive(|| set_error.set(Some(msg))),
            }
        });
    };

    Effect::new(move |_| {
        if is_admin.get() {
            refresh();
        }
    });

    let load_logs = move || {
        let role = log_role.get_untracked();
        let tail = log_tail
            .get_untracked()
            .trim()
            .parse::<u32>()
            .unwrap_or(200)
            .clamp(1, 2000);
        set_error.set(None);
        spawn_local(async move {
            match fetch_logs(&role, tail).await {
                Ok(text) => alive.if_alive(|| set_log_text.set(text)),
                Err(ApiError::Forbidden(msg)) => alive.if_alive(|| set_forbidden.set(Some(msg))),
                Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                    set_preflight_report.set(Some(report));
                    set_error.set(Some(msg));
                }),
                Err(ApiError::Message(msg)) => alive.if_alive(|| set_error.set(Some(msg))),
            }
        });
    };

    let unlock = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let pw = passphrase.get_untracked();
        if pw.trim().is_empty() {
            set_error.set(Some("Enter the AIO passphrase.".to_owned()));
            return;
        }
        set_busy.set(true);
        set_error.set(None);
        set_notice.set(None);
        spawn_local(async move {
            let body = serde_json::json!({ "passphrase": pw }).to_string();
            match post_json("/api/admin/aio/unlock", Some(body)).await {
                Ok(_) => {
                    alive.if_alive(|| {
                        set_passphrase.set(String::new());
                        set_reunlock_prompt.set(false);
                    });
                    match fetch_status().await {
                        Ok(next) => alive.if_alive(|| apply_status(next)),
                        Err(ApiError::Forbidden(msg)) => {
                            alive.if_alive(|| set_forbidden.set(Some(msg)));
                        }
                        Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                            set_preflight_report.set(Some(report));
                            set_error.set(Some(msg));
                        }),
                        Err(ApiError::Message(msg)) => alive.if_alive(|| set_error.set(Some(msg))),
                    }
                }
                Err(ApiError::Forbidden(msg)) => alive.if_alive(|| set_forbidden.set(Some(msg))),
                Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                    set_preflight_report.set(Some(report));
                    set_error.set(Some(msg));
                }),
                Err(ApiError::Message(msg)) => alive.if_alive(|| set_error.set(Some(msg))),
            }
            alive.if_alive(|| set_busy.set(false));
        });
    };

    let lock = move |_| {
        set_busy.set(true);
        set_error.set(None);
        set_notice.set(None);
        spawn_local(async move {
            let _ = post_json("/api/admin/aio/lock", None).await;
            match fetch_status().await {
                Ok(next) => alive.if_alive(|| {
                    set_log_text.set(String::new());
                    set_preflight_report.set(None);
                    apply_status(next);
                }),
                Err(ApiError::Forbidden(msg)) => alive.if_alive(|| set_forbidden.set(Some(msg))),
                Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                    set_preflight_report.set(Some(report));
                    set_error.set(Some(msg));
                }),
                Err(ApiError::Message(msg)) => alive.if_alive(|| set_error.set(Some(msg))),
            }
            alive.if_alive(|| set_busy.set(false));
        });
    };

    let run_stack_action = move |action: &'static str, label: &'static str| {
        set_busy.set(true);
        set_error.set(None);
        set_notice.set(None);
        spawn_local(async move {
            let url = format!("/api/admin/aio/stack/{action}");
            match post_json(&url, None).await {
                Ok(_) => {
                    alive.if_alive(|| set_notice.set(Some(format!("{label} completed."))));
                    match fetch_status().await {
                        Ok(next) => alive.if_alive(|| apply_status(next)),
                        Err(ApiError::Forbidden(msg)) => {
                            alive.if_alive(|| set_forbidden.set(Some(msg)));
                        }
                        Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                            set_preflight_report.set(Some(report));
                            set_error.set(Some(msg));
                        }),
                        Err(ApiError::Message(msg)) => alive.if_alive(|| set_error.set(Some(msg))),
                    }
                }
                Err(ApiError::Forbidden(msg)) => alive.if_alive(|| set_forbidden.set(Some(msg))),
                Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                    set_preflight_report.set(Some(report));
                    set_error.set(Some(msg));
                }),
                Err(ApiError::Message(msg)) => alive.if_alive(|| set_error.set(Some(msg))),
            }
            alive.if_alive(|| set_busy.set(false));
        });
    };

    let save_config = move || {
        set_busy.set(true);
        set_error.set(None);
        set_notice.set(None);
        let payload = form.get_untracked();
        spawn_local(async move {
            let body = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_owned());
            match post_json("/api/admin/aio/config", Some(body)).await {
                Ok(_) => {
                    alive.if_alive(|| {
                        set_notice.set(Some("Configuration saved.".to_owned()));
                    });
                    match fetch_status().await {
                        Ok(next) => alive.if_alive(|| apply_status(next)),
                        Err(ApiError::Forbidden(msg)) => {
                            alive.if_alive(|| set_forbidden.set(Some(msg)));
                        }
                        Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                            set_preflight_report.set(Some(report));
                            set_error.set(Some(msg));
                        }),
                        Err(ApiError::Message(msg)) => alive.if_alive(|| set_error.set(Some(msg))),
                    }
                }
                Err(ApiError::Forbidden(msg)) => alive.if_alive(|| set_forbidden.set(Some(msg))),
                Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                    set_preflight_report.set(Some(report));
                    set_error.set(Some(msg));
                }),
                Err(ApiError::Message(msg)) => alive.if_alive(|| set_error.set(Some(msg))),
            }
            alive.if_alive(|| set_busy.set(false));
        });
    };

    let run_master_action = move |action: &'static str, label: &'static str| {
        set_busy.set(true);
        set_polling_master.set(true);
        set_error.set(None);
        set_notice.set(Some(format!(
            "{label} requested. Waiting for the master container to return..."
        )));
        spawn_local(async move {
            let url = format!("/api/admin/aio/master/{action}");
            match post_json(&url, None).await {
                Ok(_) | Err(ApiError::Message(_)) => {
                    // Master container may drop the active connection while restarting itself.
                    let mut saw_down = false;
                    let mut recovered = false;
                    for _ in 0..POLL_MAX_ATTEMPTS {
                        TimeoutFuture::new(POLL_INTERVAL_MS).await;
                        if !alive.is_alive() {
                            return;
                        }
                        match fetch_status().await {
                            Ok(next) if next.enabled => {
                                if next.locked || saw_down {
                                    alive.if_alive(|| {
                                        set_reunlock_prompt.set(next.locked);
                                        set_notice.set(Some(
                                            "Master container is back online. Re-enter the passphrase to unlock."
                                                .to_owned(),
                                        ));
                                        apply_status(next);
                                    });
                                    recovered = true;
                                    break;
                                }
                            }
                            Ok(_) | Err(ApiError::Message(_)) => {
                                saw_down = true;
                            }
                            Err(ApiError::Forbidden(msg)) => {
                                alive.if_alive(|| set_forbidden.set(Some(msg)));
                                recovered = true;
                                break;
                            }
                            Err(ApiError::Preflight(_, _)) => {
                                saw_down = true;
                            }
                        }
                    }
                    if !recovered {
                        alive.if_alive(|| {
                            set_error.set(Some(
                                "Timed out waiting for the master container to come back online."
                                    .to_owned(),
                            ));
                        });
                    }
                }
                Err(ApiError::Forbidden(msg)) => alive.if_alive(|| set_forbidden.set(Some(msg))),
                Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                    set_preflight_report.set(Some(report));
                    set_error.set(Some(msg));
                }),
            }
            alive.if_alive(|| {
                set_polling_master.set(false);
                set_busy.set(false);
            });
        });
    };

    let run_preflight = move || {
        set_busy.set(true);
        set_error.set(None);
        set_notice.set(Some(
            "Checking deployment completeness and probing external services...".to_owned(),
        ));
        let payload = form.get_untracked();
        spawn_local(async move {
            let body = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_owned());
            match post_json("/api/admin/aio/preflight", Some(body)).await {
                Ok(raw) => match serde_json::from_str::<PreflightReport>(&raw) {
                    Ok(report) => alive.if_alive(|| {
                        let ready = report.ready;
                        set_preflight_report.set(Some(report));
                        set_notice.set(Some(if ready {
                            "Preflight passed. Deployment and external services are ready."
                                .to_owned()
                        } else {
                            "Preflight found blocking issues.".to_owned()
                        }));
                    }),
                    Err(err) => alive.if_alive(|| {
                        set_error.set(Some(format!("Unreadable preflight response: {err}")));
                    }),
                },
                Err(ApiError::Forbidden(msg)) => alive.if_alive(|| set_forbidden.set(Some(msg))),
                Err(ApiError::Preflight(msg, report)) => alive.if_alive(|| {
                    set_preflight_report.set(Some(report));
                    set_error.set(Some(msg));
                }),
                Err(ApiError::Message(msg)) => alive.if_alive(|| set_error.set(Some(msg))),
            }
            alive.if_alive(|| set_busy.set(false));
        });
    };

    view! {
        <div class="flex flex-col gap-3">
            <Show when=move || !is_admin.get()>
                <div class="rounded-box border border-base-300 bg-base-100 p-4">
                    <h2 class="text-base font-semibold">"AIO Orchestrator"</h2>
                    <p class="mt-1 text-sm text-warning" role="alert">
                        "Administrator access is required to manage Nodus AIO."
                    </p>
                </div>
            </Show>

            <Show when=move || is_admin.get() && forbidden.get().is_some()>
                <div class="rounded-box border border-base-300 bg-base-100 p-4">
                    <h2 class="text-base font-semibold">"AIO Orchestrator"</h2>
                    <p class="mt-1 text-sm text-error" role="alert">
                        {move || forbidden.get().unwrap_or_default()}
                    </p>
                </div>
            </Show>

            <Show when=move || error.get().is_some() && forbidden.get().is_none()>
                <div class="alert alert-error text-sm" role="alert">
                    <span>{move || error.get().unwrap_or_default()}</span>
                </div>
            </Show>

            <Show when=move || notice.get().is_some() && forbidden.get().is_none()>
                <div class="alert alert-info text-sm" role="status">
                    <span>{move || notice.get().unwrap_or_default()}</span>
                </div>
            </Show>

            <Show when=move || is_admin.get() && forbidden.get().is_none()>
                {move || {
                    let Some(current) = status.get() else {
                        return ().into_any();
                    };
                    if !current.enabled {
                        return view! {
                            <div class="rounded-box border border-base-300 bg-base-100 p-4">
                                <h2 class="text-base font-semibold">"AIO Orchestrator"</h2>
                                <p class="mt-2 text-sm opacity-80">
                                    "This server is not managed by Nodus AIO."
                                </p>
                            </div>
                        }
                        .into_any();
                    }

                    if current.locked {
                        return view! {
                            <div class="rounded-box border border-base-300 bg-base-100 p-4">
                                <h2 class="text-base font-semibold">"Unlock Nodus AIO"</h2>
                                <Show when=move || reunlock_prompt.get()>
                                    <p class="mt-1 text-sm text-info">
                                        "The master container restarted. Enter your passphrase to continue."
                                    </p>
                                </Show>
                                <p class="mt-1 text-sm opacity-75">
                                    "Enter the AIO passphrase stored in the state volume to access stack and master controls."
                                </p>
                                <form class="mt-3 flex flex-wrap items-end gap-2" on:submit=unlock>
                                    <label class="form-control flex-1 min-w-56">
                                        <span class="label-text text-xs font-medium">"AIO Passphrase"</span>
                                        <input
                                            type="password"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="AIO Passphrase"
                                            autocomplete="current-password"
                                            prop:value=move || passphrase.get()
                                            on:input=move |ev| set_passphrase.set(event_target_value(&ev))
                                        />
                                    </label>
                                    <button
                                        type="submit"
                                        class="btn btn-outline btn-primary btn-sm"
                                        disabled=move || busy.get()
                                    >
                                        "Unlock"
                                    </button>
                                </form>
                            </div>
                        }
                        .into_any();
                    }

                    let stack_state = current.stack.clone().unwrap_or_else(|| "unknown".to_owned());
                    let version = current.version.clone().unwrap_or_default();
                    let revision = current.stack_revision.clone().unwrap_or_default();
                    let outdated = current.outdated_stack;
                    let docker_error = current.docker_error.clone();
                    let containers = current.containers.clone();
                    let services = current.services.clone();

                    view! {
                        <div class="flex flex-col gap-3">
                            // Overview & Stack Actions
                            <div class="rounded-box border border-base-300 bg-base-100 p-4">
                                <div class="flex flex-wrap items-center justify-between gap-2">
                                    <div class="flex flex-wrap items-center gap-2">
                                        <h2 class="text-base font-semibold">"AIO Orchestrator"</h2>
                                        <span class=state_badge_class(&stack_state)>{stack_state.clone()}</span>
                                        {(!version.is_empty()).then(|| view! {
                                            <span class="badge badge-outline badge-sm">{format!("v{version}")}</span>
                                        })}
                                        {(!revision.is_empty()).then(|| view! {
                                            <span class="badge badge-ghost badge-sm">{format!("rev {revision}")}</span>
                                        })}
                                        {outdated.then(|| view! {
                                            <span class="badge badge-warning badge-sm">"Update available"</span>
                                        })}
                                    </div>
                                    <div class="flex flex-wrap gap-2">
                                        <button
                                            type="button"
                                            class="btn btn-ghost btn-sm"
                                            disabled=move || busy.get()
                                            on:click=move |_| refresh()
                                        >
                                            "Refresh"
                                        </button>
                                        <button
                                            type="button"
                                            class="btn btn-outline btn-sm"
                                            disabled=move || busy.get()
                                            on:click=lock
                                        >
                                            "Lock"
                                        </button>
                                    </div>
                                </div>

                                {docker_error.map(|msg| view! {
                                    <div class="alert alert-warning mt-3 text-sm" role="alert">
                                        <span>{msg}</span>
                                    </div>
                                })}

                                <div class="mt-3 flex flex-wrap gap-2">
                                    <button
                                        type="button"
                                        class="btn btn-outline btn-primary btn-sm"
                                        disabled=move || busy.get()
                                        on:click=move |_| run_stack_action("start", "Start / Restart Stack")
                                    >
                                        "Start / Restart Stack"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-outline btn-warning btn-sm"
                                        disabled=move || busy.get()
                                        on:click=move |_| run_stack_action("stop", "Stop Stack")
                                    >
                                        "Stop Stack"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-outline btn-secondary btn-sm"
                                        disabled=move || busy.get()
                                        on:click=move |_| run_stack_action("update", "Pull Updates & Restart")
                                    >
                                        "Pull Updates & Restart"
                                    </button>
                                </div>

                                <div class="mt-3 overflow-x-auto">
                                    <table class="table table-zebra table-sm w-full">
                                        <thead>
                                            <tr>
                                                <th>"Role"</th>
                                                <th>"Mode"</th>
                                                <th>"Container / Target"</th>
                                                <th>"State"</th>
                                                <th>"Health"</th>
                                                <th>"Image"</th>
                                            </tr>
                                        </thead>
                                        <tbody>
                                            {if !services.is_empty() {
                                                services
                                                    .into_iter()
                                                    .map(|svc| {
                                                        if !svc.managed {
                                                            let target = svc.target.unwrap_or_else(|| "unconfigured".to_owned());
                                                            return view! {
                                                                <tr>
                                                                    <td class="font-medium">{svc.role}</td>
                                                                    <td><span class="badge badge-secondary badge-sm">{svc.mode}</span></td>
                                                                    <td class="font-mono text-xs break-all">{target}</td>
                                                                    <td><span class="badge badge-ghost badge-sm">"external"</span></td>
                                                                    <td class="text-xs">"—"</td>
                                                                    <td class="text-xs opacity-65">"external"</td>
                                                                </tr>
                                                            }
                                                            .into_any();
                                                        }
                                                        if let Some(c) = containers.iter().find(|c| c.role == svc.role) {
                                                            let badge = state_badge_class(&c.state);
                                                            let health = c.health.clone().unwrap_or_else(|| "—".to_owned());
                                                            view! {
                                                                <tr>
                                                                    <td class="font-medium">{svc.role}</td>
                                                                    <td><span class="badge badge-info badge-sm">{svc.mode}</span></td>
                                                                    <td class="font-mono text-xs">{c.name.clone()}</td>
                                                                    <td><span class=badge>{c.state.clone()}</span></td>
                                                                    <td class="text-xs">{health}</td>
                                                                    <td class="font-mono text-xs break-all">{c.image.clone()}</td>
                                                                </tr>
                                                            }
                                                            .into_any()
                                                        } else {
                                                            let name = format!("nodus-aio-{}", svc.role);
                                                            view! {
                                                                <tr>
                                                                    <td class="font-medium">{svc.role}</td>
                                                                    <td><span class="badge badge-info badge-sm">{svc.mode}</span></td>
                                                                    <td class="font-mono text-xs">{name}</td>
                                                                    <td><span class="badge badge-ghost badge-sm">"absent"</span></td>
                                                                    <td class="text-xs">"—"</td>
                                                                    <td class="text-xs opacity-65">"—"</td>
                                                                </tr>
                                                            }
                                                            .into_any()
                                                        }
                                                    })
                                                    .collect_view()
                                                    .into_any()
                                            } else if containers.is_empty() {
                                                view! {
                                                    <tr>
                                                        <td colspan="6" class="text-sm opacity-60">
                                                            "No managed containers reported."
                                                        </td>
                                                    </tr>
                                                }
                                                .into_any()
                                            } else {
                                                containers
                                                    .into_iter()
                                                    .map(|c| {
                                                        let badge = state_badge_class(&c.state);
                                                        let health = c.health.unwrap_or_else(|| "—".to_owned());
                                                        view! {
                                                            <tr>
                                                                <td class="font-medium">{c.role}</td>
                                                                <td><span class="badge badge-info badge-sm">"managed"</span></td>
                                                                <td class="font-mono text-xs">{c.name}</td>
                                                                <td><span class=badge>{c.state}</span></td>
                                                                <td class="text-xs">{health}</td>
                                                                <td class="font-mono text-xs break-all">{c.image}</td>
                                                            </tr>
                                                        }
                                                    })
                                                    .collect_view()
                                                    .into_any()
                                            }}
                                        </tbody>
                                    </table>
                                </div>
                            </div>

                            // Role Log Viewer
                            <div class="rounded-box border border-base-300 bg-base-100 p-4">
                                <div class="flex flex-wrap items-end justify-between gap-2">
                                    <h3 class="text-sm font-semibold">"Service Logs"</h3>
                                    <div class="flex flex-wrap items-end gap-2">
                                        <label class="form-control">
                                            <span class="label-text text-xs">"Role"</span>
                                            <select
                                                class="select select-bordered select-sm mt-1"
                                                aria-label="Log service role"
                                                prop:value=move || log_role.get()
                                                on:change=move |ev| set_log_role.set(event_target_value(&ev))
                                            >
                                                {LOG_ROLES
                                                    .into_iter()
                                                    .map(|role| view! {
                                                        <option value=role>{role}</option>
                                                    })
                                                    .collect_view()}
                                            </select>
                                        </label>
                                        <label class="form-control w-24">
                                            <span class="label-text text-xs">"Tail lines"</span>
                                            <input
                                                type="number"
                                                min="1"
                                                max="2000"
                                                class="input input-bordered input-sm mt-1 w-full"
                                                aria-label="Log tail lines"
                                                prop:value=move || log_tail.get()
                                                on:input=move |ev| set_log_tail.set(event_target_value(&ev))
                                            />
                                        </label>
                                        <button
                                            type="button"
                                            class="btn btn-outline btn-sm"
                                            disabled=move || busy.get()
                                            on:click=move |_| load_logs()
                                        >
                                            "Fetch logs"
                                        </button>
                                    </div>
                                </div>
                                <pre class="mt-3 max-h-96 overflow-auto rounded-box bg-base-200 p-3 font-mono text-xs whitespace-pre-wrap">
                                    {move || {
                                        let text = log_text.get();
                                        if text.is_empty() {
                                            "Select a role and choose Fetch logs.".to_owned()
                                        } else {
                                            text
                                        }
                                    }}
                                </pre>
                            </div>

                            // Instance, TLS & Image Configuration
                            <div class="rounded-box border border-base-300 bg-base-100 p-4">
                                <h3 class="text-sm font-semibold">"Instance, TLS & Image Configuration"</h3>
                                <div class="mt-3 grid grid-cols-1 gap-3 sm:grid-cols-2">
                                    <label class="form-control">
                                        <span class="label-text text-xs">"Domain"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Domain"
                                            prop:value=move || form.get().domain
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.domain = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"Base URL"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Base URL"
                                            prop:value=move || form.get().base_url
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.base_url = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"Title"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Instance title"
                                            prop:value=move || form.get().title
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.title = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"Contact Email"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Contact email"
                                            prop:value=move || form.get().contact_email
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.contact_email = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control sm:col-span-2">
                                        <span class="label-text text-xs">"Description"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Instance description"
                                            prop:value=move || form.get().description
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.description = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"TLS Mode"</span>
                                        <select
                                            class="select select-bordered select-sm mt-1 w-full"
                                            aria-label="TLS Mode"
                                            prop:value=move || form.get().tls_mode
                                            on:change=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.tls_mode = val);
                                            }
                                        >
                                            <option value="http">"HTTP (plain)"</option>
                                            <option value="proxy">"Proxy (external TLS)"</option>
                                            <option value="auto">"Auto (Caddy ACME)"</option>
                                        </select>
                                    </label>
                                    <div class="grid grid-cols-2 gap-2">
                                        <label class="form-control">
                                            <span class="label-text text-xs">"HTTP Port"</span>
                                            <input
                                                type="number"
                                                min="1"
                                                max="65535"
                                                class="input input-bordered input-sm mt-1 w-full"
                                                aria-label="HTTP Port"
                                                prop:value=move || form.get().http_port.to_string()
                                                on:input=move |ev| {
                                                    let val = event_target_value(&ev);
                                                    set_form.update(|f| {
                                                        f.http_port = parse_port(&val, f.http_port);
                                                    });
                                                }
                                            />
                                        </label>
                                        <label class="form-control">
                                            <span class="label-text text-xs">"HTTPS Port"</span>
                                            <input
                                                type="number"
                                                min="1"
                                                max="65535"
                                                class="input input-bordered input-sm mt-1 w-full"
                                                aria-label="HTTPS Port"
                                                prop:value=move || form.get().https_port.to_string()
                                                on:input=move |ev| {
                                                    let val = event_target_value(&ev);
                                                    set_form.update(|f| {
                                                        f.https_port = parse_port(&val, f.https_port);
                                                    });
                                                }
                                            />
                                        </label>
                                    </div>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"Image Tag"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Image tag"
                                            prop:value=move || form.get().image_tag
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.image_tag = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"Backend Image"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Backend image"
                                            prop:value=move || form.get().backend_image
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.backend_image = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"Web Image"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Web image"
                                            prop:value=move || form.get().web_image
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.web_image = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"Postgres Image"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Postgres image"
                                            prop:value=move || form.get().postgres_image
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.postgres_image = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"Bootstrap Admin Email"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Bootstrap admin email"
                                            prop:value=move || form.get().bootstrap_email
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.bootstrap_email = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"Bootstrap Admin Username"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Bootstrap admin username"
                                            prop:value=move || form.get().bootstrap_username
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.bootstrap_username = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">
                                            {move || {
                                                if bootstrap_pw_set.get() {
                                                    "Bootstrap Admin Password (set; leave blank to keep)"
                                                } else {
                                                    "Bootstrap Admin Password"
                                                }
                                            }}
                                        </span>
                                        <input
                                            type="password"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="Bootstrap admin password"
                                            autocomplete="new-password"
                                            prop:value=move || form.get().bootstrap_password
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.bootstrap_password = val);
                                            }
                                        />
                                    </label>
                                    <label class="label cursor-pointer justify-start gap-2 self-end">
                                        <input
                                            type="checkbox"
                                            class="checkbox checkbox-sm"
                                            aria-label="Secure auth cookies"
                                            prop:checked=move || form.get().auth_secure_cookies
                                            on:change=move |ev| {
                                                let checked = event_target_checked(&ev);
                                                set_form.update(|f| f.auth_secure_cookies = checked);
                                            }
                                        />
                                        <span class="label-text text-xs">"auth_secure_cookies"</span>
                                    </label>
                                </div>
                                <div class="mt-3">
                                    <button
                                        type="button"
                                        class="btn btn-primary btn-sm"
                                        disabled=move || busy.get()
                                        on:click=move |_| save_config()
                                    >
                                        "Save Config"
                                    </button>
                                </div>
                            </div>

                            // Services (Managed vs. Unmanaged) & Preflight
                            <div class="rounded-box border border-base-300 bg-base-100 p-4">
                                <h3 class="text-sm font-semibold">"Services (Managed vs. Unmanaged)"</h3>
                                <p class="mt-1 text-xs opacity-75">
                                    "Choose which roles AIO manages as containers and which point to external services. AIO blocks incomplete deployments and probes external services before recreating containers."
                                </p>

                                <div class="mt-3 flex flex-col gap-2">
                                    {LOG_ROLES
                                        .into_iter()
                                        .map(|role| {
                                            let is_pg = role == "postgres";
                                            view! {
                                                <div class="grid grid-cols-1 gap-2 border-b border-base-200 pb-2 sm:grid-cols-[96px_170px_1fr] sm:items-center">
                                                    <span class="font-mono text-xs font-semibold">{role}</span>
                                                    <select
                                                        class="select select-bordered select-sm w-full"
                                                        aria-label=format!("{role} management mode")
                                                        prop:value=move || {
                                                            if form.get().services.get(role).managed {
                                                                "managed"
                                                            } else {
                                                                "unmanaged"
                                                            }
                                                        }
                                                        on:change=move |ev| {
                                                            let unmanaged = event_target_value(&ev) == "unmanaged";
                                                            set_form.update(|f| {
                                                                if let Some(svc) = f.services.get_mut(role) {
                                                                    svc.managed = !unmanaged;
                                                                }
                                                            });
                                                        }
                                                    >
                                                        <option value="managed">"Managed by AIO"</option>
                                                        <option value="unmanaged">"External / Unmanaged"</option>
                                                    </select>
                                                    {if is_pg {
                                                        view! {
                                                            <span class="text-xs opacity-65">
                                                                "Configure external host, credentials, and SSL below when unmanaged."
                                                            </span>
                                                        }
                                                        .into_any()
                                                    } else {
                                                        view! {
                                                            <Show when=move || !form.get().services.get(role).managed>
                                                                <input
                                                                    type="text"
                                                                    class="input input-bordered input-sm w-full"
                                                                    aria-label=format!("{role} external URL")
                                                                    placeholder=role_url_placeholder(role)
                                                                    prop:value=move || form.get().services.get(role).external_url.clone()
                                                                    on:input=move |ev| {
                                                                        let val = event_target_value(&ev);
                                                                        set_form.update(|f| {
                                                                            if let Some(svc) = f.services.get_mut(role) {
                                                                                svc.external_url = val;
                                                                            }
                                                                        });
                                                                    }
                                                                />
                                                            </Show>
                                                        }
                                                        .into_any()
                                                    }}
                                                </div>
                                            }
                                        })
                                        .collect_view()}
                                </div>

                                <Show when=move || !form.get().services.postgres.managed>
                                    <div class="mt-3 rounded-box border border-base-300 bg-base-200/40 p-3">
                                        <h4 class="text-xs font-semibold">"External PostgreSQL"</h4>
                                        <div class="mt-2 grid grid-cols-1 gap-2 sm:grid-cols-2">
                                            <label class="form-control">
                                                <span class="label-text text-xs">"Host / IP"</span>
                                                <input
                                                    type="text"
                                                    class="input input-bordered input-sm mt-1 w-full"
                                                    aria-label="External Postgres host"
                                                    placeholder="10.0.1.8"
                                                    prop:value=move || form.get().external_postgres.host
                                                    on:input=move |ev| {
                                                        let val = event_target_value(&ev);
                                                        set_form.update(|f| f.external_postgres.host = val);
                                                    }
                                                />
                                            </label>
                                            <label class="form-control">
                                                <span class="label-text text-xs">"Port"</span>
                                                <input
                                                    type="number"
                                                    min="1"
                                                    max="65535"
                                                    class="input input-bordered input-sm mt-1 w-full"
                                                    aria-label="External Postgres port"
                                                    prop:value=move || form.get().external_postgres.port.to_string()
                                                    on:input=move |ev| {
                                                        let val = event_target_value(&ev);
                                                        set_form.update(|f| {
                                                            f.external_postgres.port =
                                                                parse_port(&val, f.external_postgres.port);
                                                        });
                                                    }
                                                />
                                            </label>
                                            <label class="form-control">
                                                <span class="label-text text-xs">"Database"</span>
                                                <input
                                                    type="text"
                                                    class="input input-bordered input-sm mt-1 w-full"
                                                    aria-label="External Postgres database"
                                                    prop:value=move || form.get().external_postgres.database
                                                    on:input=move |ev| {
                                                        let val = event_target_value(&ev);
                                                        set_form.update(|f| f.external_postgres.database = val);
                                                    }
                                                />
                                            </label>
                                            <label class="form-control">
                                                <span class="label-text text-xs">"Username"</span>
                                                <input
                                                    type="text"
                                                    class="input input-bordered input-sm mt-1 w-full"
                                                    aria-label="External Postgres username"
                                                    prop:value=move || form.get().external_postgres.username
                                                    on:input=move |ev| {
                                                        let val = event_target_value(&ev);
                                                        set_form.update(|f| f.external_postgres.username = val);
                                                    }
                                                />
                                            </label>
                                            <label class="form-control">
                                                <span class="label-text text-xs">
                                                    {move || {
                                                        if ext_pg_pw_set.get() {
                                                            "Password (set; leave blank to keep)"
                                                        } else {
                                                            "Password"
                                                        }
                                                    }}
                                                </span>
                                                <input
                                                    type="password"
                                                    class="input input-bordered input-sm mt-1 w-full"
                                                    aria-label="External Postgres password"
                                                    autocomplete="new-password"
                                                    prop:value=move || form.get().external_postgres.password
                                                    on:input=move |ev| {
                                                        let val = event_target_value(&ev);
                                                        set_form.update(|f| f.external_postgres.password = val);
                                                    }
                                                />
                                            </label>
                                            <label class="form-control">
                                                <span class="label-text text-xs">"SSL Mode"</span>
                                                <select
                                                    class="select select-bordered select-sm mt-1 w-full"
                                                    aria-label="External Postgres SSL mode"
                                                    prop:value=move || form.get().external_postgres.ssl_mode
                                                    on:change=move |ev| {
                                                        let val = event_target_value(&ev);
                                                        set_form.update(|f| f.external_postgres.ssl_mode = val);
                                                    }
                                                >
                                                    {SSL_MODES
                                                        .into_iter()
                                                        .map(|m| view! { <option value=m>{m}</option> })
                                                        .collect_view()}
                                                </select>
                                            </label>
                                        </div>
                                    </div>
                                </Show>

                                <div class="mt-3 flex flex-wrap gap-2">
                                    <button
                                        type="button"
                                        class="btn btn-outline btn-sm"
                                        disabled=move || busy.get()
                                        on:click=move |_| run_preflight()
                                    >
                                        "Check deployment & external services"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-outline btn-primary btn-sm"
                                        disabled=move || busy.get()
                                        on:click=move |_| save_config()
                                    >
                                        "Save services"
                                    </button>
                                </div>

                                <Show when=move || preflight_report.get().is_some()>
                                    {move || {
                                        let Some(report) = preflight_report.get() else {
                                            return ().into_any();
                                        };
                                        let alert_cls = if report.ready {
                                            "alert alert-success mt-3 text-xs"
                                        } else {
                                            "alert alert-error mt-3 text-xs"
                                        };
                                        view! {
                                            <div class="mt-3">
                                                <div class=alert_cls role="status">
                                                    <span>
                                                        {if report.ready {
                                                            "Preflight passed. All checked services are ready."
                                                        } else {
                                                            "Preflight blocked start. Resolve the errors below before starting."
                                                        }}
                                                    </span>
                                                </div>
                                                {(!report.blocking_errors.is_empty()).then(|| view! {
                                                    <ul class="mt-2 list-disc pl-5 text-xs text-error">
                                                        {report
                                                            .blocking_errors
                                                            .into_iter()
                                                            .map(|e| view! { <li>{e}</li> })
                                                            .collect_view()}
                                                    </ul>
                                                })}
                                                {(!report.warnings.is_empty()).then(|| view! {
                                                    <ul class="mt-2 list-disc pl-5 text-xs text-warning">
                                                        {report
                                                            .warnings
                                                            .into_iter()
                                                            .map(|w| view! { <li>{w}</li> })
                                                            .collect_view()}
                                                    </ul>
                                                })}
                                                <div class="mt-2 overflow-x-auto">
                                                    <table class="table table-zebra table-sm w-full">
                                                        <thead>
                                                            <tr>
                                                                <th>"Role"</th>
                                                                <th>"Mode"</th>
                                                                <th>"Target"</th>
                                                                <th>"Status"</th>
                                                                <th>"Detail"</th>
                                                            </tr>
                                                        </thead>
                                                        <tbody>
                                                            {report
                                                                .checks
                                                                .into_iter()
                                                                .map(|c| {
                                                                    let badge = check_badge_class(&c.status);
                                                                    let label = if c.status == "ok" {
                                                                        match c.detected_type.as_deref() {
                                                                            Some(t) => format!("Verified: {t}"),
                                                                            None => c.status.clone(),
                                                                        }
                                                                    } else {
                                                                        c.status.clone()
                                                                    };
                                                                    let latency = c
                                                                        .latency_ms
                                                                        .map(|ms| format!(" ({ms} ms)"))
                                                                        .unwrap_or_default();
                                                                    let target = c.target.unwrap_or_else(|| "—".to_owned());
                                                                    view! {
                                                                        <tr>
                                                                            <td class="font-mono text-xs">{c.role}</td>
                                                                            <td class="text-xs">{c.mode}</td>
                                                                            <td class="font-mono text-xs break-all">{target}</td>
                                                                            <td class="text-xs">
                                                                                <span class=badge>{label}</span>
                                                                                {latency}
                                                                            </td>
                                                                            <td class="text-xs">{c.detail}</td>
                                                                        </tr>
                                                                    }
                                                                })
                                                                .collect_view()}
                                                        </tbody>
                                                    </table>
                                                </div>
                                            </div>
                                        }
                                        .into_any()
                                    }}
                                </Show>
                            </div>

                            // Master Container & Volumes
                            <div class="rounded-box border border-base-300 bg-base-100 p-4">
                                <h3 class="text-sm font-semibold">"Master Container & Volumes"</h3>
                                <div class="mt-2 flex flex-wrap gap-4">
                                    <label class="label cursor-pointer justify-start gap-2">
                                        <input
                                            type="checkbox"
                                            class="checkbox checkbox-sm"
                                            aria-label="auto_create_volumes"
                                            prop:checked=move || form.get().auto_create_volumes
                                            on:change=move |ev| {
                                                let checked = event_target_checked(&ev);
                                                set_form.update(|f| f.auto_create_volumes = checked);
                                            }
                                        />
                                        <span class="label-text text-xs">"auto_create_volumes"</span>
                                    </label>
                                    <label class="label cursor-pointer justify-start gap-2">
                                        <input
                                            type="checkbox"
                                            class="checkbox checkbox-sm"
                                            aria-label="allow_master_self_update"
                                            prop:checked=move || form.get().allow_master_self_update
                                            on:change=move |ev| {
                                                let checked = event_target_checked(&ev);
                                                set_form.update(|f| f.allow_master_self_update = checked);
                                            }
                                        />
                                        <span class="label-text text-xs">"allow_master_self_update"</span>
                                    </label>
                                </div>

                                <div class="mt-3 grid grid-cols-1 gap-3 sm:grid-cols-2">
                                    <label class="form-control">
                                        <span class="label-text text-xs">"master_image"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="master_image"
                                            prop:value=move || form.get().master_image
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.master_image = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"master_image_tag"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="master_image_tag"
                                            prop:value=move || form.get().master_image_tag
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.master_image_tag = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"state_volume"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="state_volume"
                                            prop:value=move || form.get().state_volume
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.state_volume = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"sockets_volume"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="sockets_volume"
                                            prop:value=move || form.get().sockets_volume
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.sockets_volume = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"caddy_volume"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="caddy_volume"
                                            prop:value=move || form.get().caddy_volume
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.caddy_volume = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"data_volume"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="data_volume"
                                            prop:value=move || form.get().data_volume
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.data_volume = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"postgres_volume"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="postgres_volume"
                                            prop:value=move || form.get().postgres_volume
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.postgres_volume = val);
                                            }
                                        />
                                    </label>
                                    <label class="form-control">
                                        <span class="label-text text-xs">"caddy_data_volume"</span>
                                        <input
                                            type="text"
                                            class="input input-bordered input-sm mt-1 w-full"
                                            aria-label="caddy_data_volume"
                                            prop:value=move || form.get().caddy_data_volume
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                set_form.update(|f| f.caddy_data_volume = val);
                                            }
                                        />
                                    </label>
                                </div>

                                <div class="mt-3 flex flex-wrap gap-2">
                                    <button
                                        type="button"
                                        class="btn btn-outline btn-primary btn-sm"
                                        disabled=move || busy.get()
                                        on:click=move |_| save_config()
                                    >
                                        "Save Config"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-outline btn-warning btn-sm"
                                        disabled=move || busy.get() || polling_master.get()
                                        on:click=move |_| run_master_action("restart", "Restart Master")
                                    >
                                        "Restart Master"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-outline btn-secondary btn-sm"
                                        disabled=move || busy.get() || polling_master.get()
                                        on:click=move |_| run_master_action("update", "Update Master Image")
                                    >
                                        "Update Master Image"
                                    </button>
                                </div>
                            </div>
                        </div>
                    }
                    .into_any()
                }}
            </Show>
        </div>
    }
}
