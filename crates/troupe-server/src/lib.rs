//! The loopback HTTP API and the bundled web application.
//!
//! The web app is a *view of the same registry* as the CLI and the MCP server:
//! `GET /api/capabilities` calls `Registry::search`, `POST /api/invoke` calls
//! `Registry::dispatch`, and no endpoint holds business logic of its own.
//!
//! Security, mirroring devd:
//! 1. a bearer token, 256 bits from the OS RNG, required on every `/api/*` call;
//! 2. a loopback bind only;
//! 3. a host allow-list (`127.0.0.1:PORT`, `localhost:PORT`, `[::1]:PORT`);
//! 4. an origin check and no CORS headers: a foreign `Origin` is refused and
//!    `OPTIONS` is never answered.
//!
//! A browser cannot claim to be a person: the server sets the actor to
//! `human:web` for the web app, which is a person at a surface, and a gated
//! call returns a plan + single-use token; `POST /api/approve` replays the
//! server's stored record of the invocation, never arguments from the client.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use troupe_core::{
    Actor, Approval, Ctx, InvokeRequest, Registry, Result, Surface, TroupeError,
};

/// The web app, bundled into the binary.
pub const WEB_APP: &str = include_str!("../web/index.html");
/// The complete written guide, served at /guide as plain text.
pub const GUIDE: &str = include_str!("../../../docs/guide.md");
pub const GUIDE_APP: &str = include_str!("../web/guide.html");
const MERMAID_JS: &[u8] = include_bytes!("../web/mermaid.min.js");

/// Shared state for every handler.
pub struct AppState {
    pub registry: Arc<Registry>,
    pub ctx: Ctx,
    pub token: String,
    /// The bound port. Starts as the requested port (0 = OS-chosen) and is
    /// replaced with the actual bound port by `serve` before routing, which
    /// is what the host allow-list must compare against.
    pub port: std::sync::atomic::AtomicU16,
    /// The model catalogue is fetched from OpenRouter (three network calls);
    /// cache it for a few minutes so a page load does not pay for it.
    models_cache: std::sync::Mutex<Option<(std::time::Instant, Value)>>,
    /// How long a cached catalogue is considered fresh.
    pub models_ttl: std::time::Duration,
    /// Bind all interfaces (`0.0.0.0`) and accept a Host header naming this
    /// machine's IP on the port. On by default, like Kaya's web console, so a
    /// phone on the tailnet or LAN can open the app with no extra flag.
    /// `troupe web --no-lan` (or `.with_lan(false)`) limits it to loopback.
    pub lan: bool,
}

impl AppState {
    pub fn new(registry: Arc<Registry>, ctx: Ctx, port: u16) -> Self {
        Self { registry, ctx, token: new_token(), port: std::sync::atomic::AtomicU16::new(port), models_cache: std::sync::Mutex::new(None), models_ttl: std::time::Duration::from_secs(600), lan: true }
    }

    /// Choose LAN mode explicitly. In LAN mode the server binds every interface
    /// and accepts a Host header whose host part is an IP address on the bound
    /// port. The bearer token, the Origin check against the same host and the
    /// absence of CORS still apply to every request. With `false`, only
    /// loopback is bound and accepted.
    pub fn with_lan(mut self, on: bool) -> Self {
        self.lan = on;
        self
    }

    /// The port the host allow-list and origin check compare against.
    pub fn bound_port(&self) -> u16 {
        self.port.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// A 256-bit bearer token, hex-encoded, from the OS RNG.
pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut bytes);
    } else {
        // Windows: a GUID pair is 32 bytes of OS entropy.
        let g1 = uuid::Uuid::new_v4();
        let g2 = uuid::Uuid::new_v4();
        bytes[..16].copy_from_slice(g1.as_bytes());
        bytes[16..].copy_from_slice(g2.as_bytes());
    }
    hex::encode(bytes)
}

/// The application router, exposed so tests can drive it without a socket.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/guide", get(guide_page))
        .route("/fonts/InterVariable.woff2", get(font_inter))
        .route("/social/instagram.png", get(social_icon_instagram))
        .route("/social/tiktok.png", get(social_icon_tiktok))
        .route("/social/youtube.svg", get(social_icon_youtube))
        .route("/guide-assets/mermaid.min.js", get(mermaid_js))
        .route("/guide-assets/troupe.svg", get(guide_icon))
        .route("/guide/:name", get(guide_doc))
        .route("/api/session", get(api_session))
        .route("/api/capabilities", get(api_capabilities))
        .route("/api/capabilities/:id", get(api_capability))
        .route("/api/groups", get(api_groups))
        .route("/api/invoke", post(api_invoke))
        .route("/api/approve", post(api_approve))
        .route("/api/deny", post(api_deny))
        .route("/api/approvals", get(api_approvals))
        .route("/api/personas", get(api_personas))
        .route("/api/characters", get(api_characters))
        .route("/api/characters/:id", get(api_character))
        .route("/api/scripts", get(api_scripts))
        .route("/api/scripts/:id", get(api_script))
        .route("/api/promos", get(api_promos))
        .route("/api/clips", get(api_clips))
        .route("/api/clip-cost", get(api_clip_cost))
        .route("/api/assets", get(api_assets))
        .route("/api/skills", get(api_skills))
        .route("/api/runs", get(api_runs))
        .route("/api/ledger", get(api_ledger))
        .route("/api/audit", get(api_audit))
        .route("/api/hooks", get(api_hooks))
        .route("/api/projects", get(api_projects))
        .route("/api/projects/:id", get(api_project))
        .route("/api/social", get(api_social))
        .route("/api/models", get(api_models))
        .route("/api/stats", get(api_stats))
        .route("/api/media/*path", get(serve_media))
        .route("/api/character-media/*path", get(serve_character_media))
        .route("/api/upload", post(api_upload))
        .route("/api/library", get(api_library))
        .route("/api/automations", get(api_automations_list))
        .route("/api/library/tag", post(api_library_tag))
        .route("/api/library/delete", post(api_library_delete))
        .layer(axum::extract::DefaultBodyLimit::max(48 * 1024 * 1024))
        .layer(axum::middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

/// The host allow-list + origin check + bearer token, applied to every route.
async fn guard(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    // OPTIONS is never answered: there is no CORS.
    if request.method() == axum::http::Method::OPTIONS {
        return (StatusCode::METHOD_NOT_ALLOWED, "no CORS").into_response();
    }
    // Host allow-list: exactly 127.0.0.1:PORT, localhost:PORT or [::1]:PORT.
    // A missing or empty Host is refused, not waved through (HTTP/1.0 clients
    // can omit it).
    let host = headers.get("host").and_then(|h| h.to_str().ok()).unwrap_or("").to_lowercase();
    let allowed = [format!("127.0.0.1:{}", state.bound_port()), format!("localhost:{}", state.bound_port()), format!("[::1]:{}", state.bound_port())];
    let host_ok = allowed.iter().any(|a| a == &host) || (state.lan && lan_host_ok(&host, state.bound_port()));
    if !host_ok {
        return (StatusCode::FORBIDDEN, "host not allowed").into_response();
    }
    // Origin check: a foreign Origin is refused outright. The comparison is exact
    // (with the port, or without it), so `http://127.0.0.1.evil.com` is not
    // accepted as "http://127.0.0.1".
    if let Some(origin) = headers.get("origin").and_then(|o| o.to_str().ok()) {
        let origin = origin.to_lowercase();
        let origins = [
            format!("http://127.0.0.1:{}", state.bound_port()),
            format!("http://localhost:{}", state.bound_port()),
            format!("http://[::1]:{}", state.bound_port()),
            "http://127.0.0.1".to_string(),
            "http://localhost".to_string(),
            "http://[::1]".to_string(),
        ];
        let origin_ok = origins.iter().any(|o| o == &origin)
            || (state.lan
                && origin
                    .strip_prefix("http://")
                    .map(|rest| lan_host_ok(rest, state.bound_port()))
                    .unwrap_or(false));
        if !origin_ok {
            return (StatusCode::FORBIDDEN, "origin not allowed").into_response();
        }
    }
    // A bearer token on every /api/* call. Media subresources (<img>/<video>
    // src) cannot carry a header, so GET /api/media/* also accepts the same
    // token as a `?token=` query parameter — and nothing else does.
    let path = request.uri().path().to_string();
    if path.starts_with("/api/") {
        let header_ok = headers
            .get("authorization")
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.strip_prefix("Bearer "))
            .map(|t| constant_time_eq(t, &state.token))
            .unwrap_or(false);
        let query_ok = (path.starts_with("/api/media/") || path.starts_with("/api/character-media/"))
            && request.method() == axum::http::Method::GET
            && request
                .uri()
                .query()
                .map(|q| {
                    q.split('&').any(|kv| {
                        let mut it = kv.splitn(2, '=');
                        it.next() == Some("token") && it.next().map(|t| constant_time_eq(t, &state.token)).unwrap_or(false)
                    })
                })
                .unwrap_or(false);
        if !header_ok && !query_ok {
            return (StatusCode::UNAUTHORIZED, "missing or bad token").into_response();
        }
    }
    next.run(request).await
}

/// A Host value in LAN mode: `<ip>:<port>` (IPv4 or bracketed IPv6) where the
/// host is a literal IP address, so a DNS-rebinding name cannot match.
fn lan_host_ok(host: &str, port: u16) -> bool {
    let Some((h, p)) = host.rsplit_once(':') else { return false };
    if p != port.to_string() {
        return false;
    }
    let h = h.trim_start_matches('[').trim_end_matches(']');
    h.parse::<std::net::IpAddr>().is_ok()
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A named doc page under /guide/<name> so links inside the guide work in the
/// browser. Only the docs that ship in this release are served.
async fn guide_doc(Path(name): Path<String>) -> Response {
    let clean = name.trim_end_matches(".md");
    let text: &str = match clean {
        "architecture" => include_str!("../../../docs/architecture.md"),
        "automation" => include_str!("../../../docs/automation.md"),
        "browser" => include_str!("../../../docs/browser.md"),
        "guide" => include_str!("../../../docs/guide.md"),
        "hooks" => include_str!("../../../docs/hooks.md"),
        "mcp" => include_str!("../../../docs/mcp.md"),
        "mini-studio" => include_str!("../../../docs/mini-studio.md"),
        "projects" => include_str!("../../../docs/projects.md"),
        "reference" => include_str!("../../../docs/reference.md"),
        "skills" => include_str!("../../../docs/skills.md"),
        "social" => include_str!("../../../docs/social.md"),
        _ => return (StatusCode::NOT_FOUND, "no such guide page").into_response(),
    };
    axum::response::Html(GUIDE_APP.replace("__GUIDE__", &serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into()))).into_response()
}

async fn guide_icon() -> impl IntoResponse {
    ([(axum::http::header::CONTENT_TYPE, "image/svg+xml"), (axum::http::header::CACHE_CONTROL, "public, max-age=86400")], include_bytes!("../web/guide-assets/troupe.svg"))
}

async fn mermaid_js() -> impl IntoResponse {
    (
        [
            (axum::http::header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        MERMAID_JS,
    )
}

async fn font_inter() -> impl IntoResponse {
    (
        [
            (axum::http::header::CONTENT_TYPE, "font/woff2"),
            (axum::http::header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        include_bytes!("../web/fonts/InterVariable.woff2").as_slice(),
    )
}

async fn social_icon_instagram() -> impl IntoResponse {
    static_asset(include_bytes!("../web/social/instagram.png"), "image/png")
}

async fn social_icon_tiktok() -> impl IntoResponse {
    static_asset(include_bytes!("../web/social/tiktok.png"), "image/png")
}

async fn social_icon_youtube() -> impl IntoResponse {
    static_asset(include_bytes!("../web/social/youtube.svg"), "image/svg+xml")
}

fn static_asset(bytes: &'static [u8], content_type: &'static str) -> impl IntoResponse {
    (
        [
            (axum::http::header::CONTENT_TYPE, content_type),
            (axum::http::header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        bytes,
    )
}

async fn guide_page() -> impl IntoResponse {
    // The guide is Markdown; the viewer page renders it. No token: a guide is public.
    axum::response::Html(GUIDE_APP.replace("__GUIDE__", &serde_json::to_string(GUIDE).unwrap_or_else(|_| "\"\"".into())))
}

async fn index(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    // The page is same-origin and must present the bearer token on its own
    // /api calls; the server injects it here, so the page never has to embed it.
    let html = WEB_APP.replace("__TROUPE_TOKEN__", &state.token);
    axum::response::Html(html)
}

fn err_response(e: &TroupeError) -> Response {
    let status = match e {
        TroupeError::NotFound(_) => StatusCode::NOT_FOUND,
        TroupeError::Denied(_) => StatusCode::FORBIDDEN,
        TroupeError::ApprovalRequired { .. } => StatusCode::ACCEPTED,
        TroupeError::Invalid(_) => StatusCode::BAD_REQUEST,
        TroupeError::Conflict(_) => StatusCode::CONFLICT,
        TroupeError::Budget(_) => StatusCode::PAYMENT_REQUIRED,
        TroupeError::Unsupported(_) => StatusCode::NOT_IMPLEMENTED,
        _ => StatusCode::BAD_GATEWAY,
    };
    (status, Json(json!({"error": e.to_json()}))).into_response()
}

async fn api_session(State(state): State<Arc<AppState>>) -> Response {
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "port": state.bound_port(),
        "lan": state.lan,
        "home": state.ctx.paths.root.display().to_string(),
        "groups": state.registry.groups(),
        "pending_approvals": state.ctx.store.list_approvals(Some("pending")).map(|l| l.len()).unwrap_or(0),
        "actor": "human:web",
    }))
    .into_response()
}

#[derive(Deserialize)]
struct SearchQuery {
    group: Option<String>,
    query: Option<String>,
    limit: Option<usize>,
}

async fn api_capabilities(State(state): State<Arc<AppState>>, Query(q): Query<SearchQuery>) -> Response {
    let caps = state.registry.search(q.query.as_deref(), q.group.as_deref(), q.limit.unwrap_or(200).min(500));
    Json(json!({"capabilities": caps})).into_response()
}

async fn api_capability(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match state.registry.get(&id) {
        Some(cap) => Json(cap.info()).into_response(),
        None => err_response(&TroupeError::not_found(format!("no capability `{id}`"))),
    }
}

async fn api_groups(State(state): State<Arc<AppState>>) -> Response {
    Json(json!({"groups": state.registry.groups()})).into_response()
}

#[derive(Deserialize)]
struct InvokeBody {
    id: String,
    #[serde(default)]
    args: Value,
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    run: Option<String>,
    #[serde(default)]
    key: Option<String>,
}

async fn api_invoke(State(state): State<Arc<AppState>>, Json(body): Json<InvokeBody>) -> Response {
    let mut ctx = state.ctx.clone();
    ctx.actor = Actor::human(Surface::Http);
    ctx.surface = Surface::Http;
    let mut req = InvokeRequest::new(body.id).args(body.args).dry_run(body.dry_run);
    if let Some(r) = body.run {
        req = req.run(r);
    }
    if let Some(k) = body.key {
        req = req.idempotency_key(k);
    }
    // A web caller is a person at a browser; gated calls still need an explicit
    // approval through the token flow below, never an assert from the client.
    match state.registry.dispatch(&ctx, &req, Approval::NotRequired) {
        Ok(r) => Json(r.to_json()).into_response(),
        Err(e @ TroupeError::ApprovalRequired { .. }) => {
            // The token belongs to this exact invocation. It comes from the
            // error the dispatcher raised, never from "newest pending".
            let token = match &e {
                TroupeError::ApprovalRequired { token: Some(t), .. } => Some(t.clone()),
                _ => None,
            };
            Json(json!({"ok": false, "error": e.to_json(), "approval_token": token})).into_response()
        }
        Err(e) => err_response(&e),
    }
}

#[derive(Deserialize)]
struct TokenBody {
    token: String,
}

async fn api_approve(State(state): State<Arc<AppState>>, Json(body): Json<TokenBody>) -> Response {
    match state.registry.approve(&state.ctx, &body.token) {
        Ok(r) => Json(r.to_json()).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_deny(State(state): State<Arc<AppState>>, Json(body): Json<TokenBody>) -> Response {
    match state.registry.deny(&state.ctx, &body.token) {
        Ok(()) => Json(json!({"denied": true})).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_approvals(State(state): State<Arc<AppState>>) -> Response {
    let list = state.ctx.store.list_approvals(None).unwrap_or_default();
    Json(json!({"approvals": list.iter().map(|a| json!({"token": a.token, "capability": a.capability, "state": a.state, "plan": a.plan, "created_at": a.created_at})).collect::<Vec<_>>()})).into_response()
}

async fn api_personas(State(state): State<Arc<AppState>>) -> Response {
    // One Characters list: hand-made Elements plus every character pack,
    // synced into persona rows (packs are tagged meta.source = "pack").
    // `cast.sync` runs the same upsert the CLI seeding does; `cast.list` is
    // the fallback for a pack whose persona row could not be written.
    let _ = read_via(&state.ctx, &state.registry, "cast.sync", json!({}));
    let mut list = state.ctx.store.list_personas().unwrap_or_default();
    if let Ok(v) = read_via(&state.ctx, &state.registry, "cast.list", json!({})) {
        for c in v.get("characters").and_then(Value::as_array).cloned().unwrap_or_default() {
            let id = c.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            if !id.is_empty() && !list.iter().any(|p| p.get("id").and_then(Value::as_str) == Some(id.as_str())) {
                list.push(json!({"id": id, "name": c.get("display_name").cloned().unwrap_or(json!(id)), "handle": format!("@{id}"), "status": "active", "identity": {}, "voice": {}, "brand_kit": {}, "meta": {"source": "pack", "niche": c.get("niche")}}));
            }
        }
    }
    Json(json!({"personas": list})).into_response()
}

#[derive(Deserialize)]
struct CharacterFilter {
    character: Option<String>,
}

async fn api_characters(State(state): State<Arc<AppState>>) -> Response {
    match read_via(&state.ctx, &state.registry, "cast.list", json!({})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_character(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match read_via(&state.ctx, &state.registry, "cast.get", json!({"id": id})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_scripts(State(state): State<Arc<AppState>>, Query(q): Query<CharacterFilter>) -> Response {
    match read_via(&state.ctx, &state.registry, "script.list", json!({"character": q.character})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_script(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match read_via(&state.ctx, &state.registry, "script.get", json!({"id": id})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_promos(State(state): State<Arc<AppState>>) -> Response {
    match read_via(&state.ctx, &state.registry, "promo.list", json!({})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_clips(State(state): State<Arc<AppState>>, Query(q): Query<CharacterFilter>) -> Response {
    match read_via(&state.ctx, &state.registry, "beat.clips", json!({"character": q.character})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_clip_cost(State(state): State<Arc<AppState>>, Query(q): Query<CharacterFilter>) -> Response {
    // `character` doubles as the clip filter here: pass ?character=<clip id> or nothing.
    match read_via(&state.ctx, &state.registry, "beat.cost", json!({"clip": q.character})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

/// The Assets library: files the person uploaded for reuse across tools and
/// projects (images, clips, voice), newest first, with their tags.
async fn api_library(State(state): State<Arc<AppState>>) -> Response {
    let all = state.ctx.store.list_assets(None, 2000).unwrap_or_default();
    let mut out: Vec<Value> = all
        .into_iter()
        .filter(|a| a.get("kind").and_then(Value::as_str).map(|k| matches!(k, "image" | "video" | "audio")).unwrap_or(false))
        .filter(|a| a.get("path").and_then(Value::as_str).map(|p| !p.is_empty()).unwrap_or(false))
        .map(|mut a| {
            // meta is stored as a JSON string; return it parsed (an object) so the app reads tags directly.
            if let Some(raw) = a.get("meta").and_then(Value::as_str) {
                if let Ok(v) = serde_json::from_str::<Value>(raw) {
                    a["meta"] = v;
                }
            }
            a
        })
        .collect();
    out.truncate(500);
    Json(json!({"assets": out})).into_response()
}

#[derive(Deserialize)]
struct AssetTagBody {
    id: String,
    /// Tags to set (replaces the stored list); empty clears them; omitted keeps them.
    tags: Option<Vec<String>>,
    /// Optional display name.
    title: Option<String>,
}

/// Set the name/tags on an uploaded asset in the library.
async fn api_library_tag(State(state): State<Arc<AppState>>, Json(body): Json<AssetTagBody>) -> Response {
    let all = state.ctx.store.list_assets(None, 5000).unwrap_or_default();
    let Some(mut row) = all.into_iter().find(|a| a.get("id").and_then(Value::as_str) == Some(body.id.as_str())) else {
        return (StatusCode::NOT_FOUND, "no asset with that id").into_response();
    };
    let mut meta: Value = row.get("meta").and_then(Value::as_str).and_then(|s| serde_json::from_str(s).ok()).unwrap_or(json!({}));
    // Unwrap a stored JSON string (older rows double-encoded the meta value).
    if let Some(inner) = meta.as_str() {
        if let Ok(v) = serde_json::from_str::<Value>(inner) {
            meta = v;
        }
    }
    if !meta.is_object() {
        meta = json!({});
    }
    let tags: Vec<String> = match &body.tags {
        Some(list) => {
            let t: Vec<String> = list.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
            meta["tags"] = json!(t);
            t
        }
        None => meta.get("tags").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default(),
    };
    if let Some(t) = &body.title {
        meta["title"] = json!(t.trim());
        row["prompt"] = json!(t.trim());
    }
    let _ = state.ctx.store.insert_asset(&json!({
        "id": body.id, "run_id": row.get("run_id").cloned().unwrap_or(Value::Null), "persona_id": row.get("persona_id").cloned().unwrap_or(Value::Null),
        "kind": row.get("kind").cloned().unwrap_or(json!("image")), "path": row.get("path").cloned().unwrap_or(Value::Null),
        "url": row.get("url").cloned().unwrap_or(Value::Null), "model": row.get("model").cloned().unwrap_or(Value::Null),
        "prompt": row.get("prompt").cloned().unwrap_or(Value::Null), "job_id": row.get("job_id").cloned().unwrap_or(Value::Null),
        "meta": meta.to_string(), "created_at": row.get("created_at").cloned().unwrap_or(Value::Null),
    }));
    Json(json!({"ok": true, "id": body.id, "tags": tags, "meta": meta})).into_response()
}

#[derive(Deserialize)]
struct AssetDeleteBody {
    id: String,
}

/// Remove an asset from the library. Uploaded files (capability=upload) are
/// deleted from disk; generated media files stay on disk but leave the list.
async fn api_library_delete(State(state): State<Arc<AppState>>, Json(body): Json<AssetDeleteBody>) -> Response {
    let all = state.ctx.store.list_assets(None, 5000).unwrap_or_default();
    let Some(row) = all.into_iter().find(|a| a.get("id").and_then(Value::as_str) == Some(body.id.as_str())) else {
        return (StatusCode::NOT_FOUND, "no asset with that id").into_response();
    };
    let is_upload = row.get("meta").and_then(Value::as_str).and_then(|m| serde_json::from_str::<Value>(m).ok()).map(|m| m.get("capability").and_then(Value::as_str) == Some("upload")).unwrap_or(false);
    if is_upload {
        if let Some(path) = row.get("path").and_then(Value::as_str) {
            let outputs = state.ctx.paths.outputs();
            let p = std::path::Path::new(path);
            let inside = outputs.canonicalize().ok().zip(p.canonicalize().ok()).map(|(o, f)| f.starts_with(&o)).unwrap_or(false);
            if inside {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    match state.ctx.store.delete_asset(&body.id) {
        Ok(true) => Json(json!({"ok": true, "id": body.id})).into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "no asset with that id").into_response(),
        Err(e) => err_response(&e),
    }
}


#[derive(Deserialize)]
struct AutomationQuery {
    project: Option<String>,
}

async fn api_automations_list(State(state): State<Arc<AppState>>, Query(q): Query<AutomationQuery>) -> Response {
    match read_via(&state.ctx, &state.registry, "automation.list", json!({"project": q.project})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_assets(State(state): State<Arc<AppState>>) -> Response {
    Json(json!({"assets": state.ctx.store.list_assets(None, 200).unwrap_or_default()})).into_response()
}

async fn api_runs(State(state): State<Arc<AppState>>) -> Response {
    let runs = state.ctx.store.list_runs(50).unwrap_or_default();
    Json(json!({"runs": runs.iter().map(|r| json!({"id": r.id, "goal": r.goal, "mode": r.mode, "state": r.state, "cost_usd": r.cost_usd, "created_at": r.created_at})).collect::<Vec<_>>()})).into_response()
}

async fn api_ledger(State(state): State<Arc<AppState>>) -> Response {
    let total = state.ctx.store.spend_total(None).unwrap_or(0.0);
    let rows = state.ctx.store.list_spend(100).unwrap_or_default();
    Json(json!({
        "total_usd": total,
        "cap_usd": state.ctx.settings.budget_cap_usd,
        "rows": rows.iter().map(|r| json!({"capability": r.capability, "model": r.model, "kind": r.kind, "estimated_usd": r.estimated_usd, "actual_usd": r.actual_usd, "status": r.status, "created_at": r.created_at})).collect::<Vec<_>>()
    })).into_response()
}

async fn api_audit(State(state): State<Arc<AppState>>) -> Response {
    Json(json!({"audit": state.ctx.store.recent_audit(100).unwrap_or_default()})).into_response()
}

async fn api_skills(State(state): State<Arc<AppState>>) -> Response {
    // Read skills through the capability so the list logic stays in one place.
    let mut ctx = state.ctx.clone();
    ctx.actor = Actor::human(Surface::Http);
    ctx.surface = Surface::Http;
    match state.registry.dispatch(&ctx, &InvokeRequest::new("skills.list").args(json!({})), Approval::NotRequired) {
        Ok(r) => Json(r.outcome.map(|o| o.data).unwrap_or_else(|| json!({"skills": []}))).into_response(),
        Err(e) => err_response(&e),
    }
}

/// Dispatch a read capability as a human at the web surface and return its data.
fn read_via(ctx: &Ctx, registry: &Registry, id: &str, args: Value) -> Result<Value> {
    let mut c = ctx.clone();
    c.actor = Actor::human(Surface::Http);
    c.surface = Surface::Http;
    let r = registry.dispatch(&c, &InvokeRequest::new(id).args(args), Approval::NotRequired)?;
    Ok(r.outcome.map(|o| o.data).unwrap_or(Value::Null))
}

async fn api_hooks(State(state): State<Arc<AppState>>) -> Response {
    match read_via(&state.ctx, &state.registry, "hooks.formats", json!({})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_projects(State(state): State<Arc<AppState>>) -> Response {
    match read_via(&state.ctx, &state.registry, "project.list", json!({"limit": 100})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_project(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match read_via(&state.ctx, &state.registry, "project.get", json!({"id": id})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_social(State(state): State<Arc<AppState>>) -> Response {
    match read_via(&state.ctx, &state.registry, "social.status", json!({})) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err_response(&e),
    }
}

async fn api_models(State(state): State<Arc<AppState>>, Query(q): Query<ModelsQuery>) -> Response {
    // A fresh cached catalogue answers immediately; a stale or missing one
    // fetches three OpenRouter lists once (hundreds of ms) and is remembered.
    if !q.refresh.unwrap_or(false) {
        if let Ok(guard) = state.models_cache.lock() {
            if let Some((at, value)) = guard.as_ref() {
                if at.elapsed() < state.models_ttl {
                    return Json(value.clone()).into_response();
                }
            }
        }
    }
    let video = read_via(&state.ctx, &state.registry, "media.models", json!({})).unwrap_or_else(|_| json!({"known": [], "openrouter": []}));
    let images = read_via(&state.ctx, &state.registry, "image.models", json!({})).unwrap_or_else(|_| json!({"models": []}));
    let audio = read_via(&state.ctx, &state.registry, "audio.models", json!({})).unwrap_or_else(|_| json!({"models": []}));
    // Text models: the public chat catalogue (no spend, no key).
    let text: Vec<Value> = state.ctx.http.get(&format!("{}/api/v1/models", state.ctx.settings.openrouter_origin.trim_end_matches('/')), None)
        .ok()
        .and_then(|(_, v)| v.get("data").and_then(Value::as_array).cloned())
        .map(|list| {
            list.into_iter()
                .filter_map(|m| {
                    let id = m.get("id").and_then(Value::as_str)?.to_string();
                    let arch = m.pointer("/architecture/modality").and_then(Value::as_str).unwrap_or("text->text");
                    if !arch.starts_with("text->") { return None; }
                    Some(json!({"id": id, "name": m.get("name").and_then(Value::as_str).unwrap_or(&id)}))
                })
                .collect()
        })
        .unwrap_or_default();
    let value = json!({
        "known": video.get("known").cloned().unwrap_or(json!([])),
        "openrouter": video.get("openrouter").cloned().unwrap_or(json!([])),
        "images": images.get("models").cloned().unwrap_or(json!([])),
        "audio": audio.get("models").cloned().unwrap_or(json!([])),
        "text": text,
    });
    // Only remember a non-empty answer: a network failure must not be cached
    // for ten minutes.
    let has_any = value.get("openrouter").and_then(Value::as_array).map(|a| !a.is_empty()).unwrap_or(false)
        || value.get("images").and_then(Value::as_array).map(|a| !a.is_empty()).unwrap_or(false);
    if has_any {
        if let Ok(mut guard) = state.models_cache.lock() {
            *guard = Some((std::time::Instant::now(), value.clone()));
        }
    }
    Json(value).into_response()
}

#[derive(Deserialize)]
struct ModelsQuery {
    refresh: Option<bool>,
}

async fn api_stats(State(state): State<Arc<AppState>>) -> Response {
    let by_kind = state.ctx.store.asset_counts_by_kind().unwrap_or_default();
    let asset_total: usize = by_kind.values().sum();
    let personas = state.ctx.store.list_personas().unwrap_or_default();
    let runs = state.ctx.store.list_runs(500).unwrap_or_default();
    let total = state.ctx.store.spend_total(None).unwrap_or(0.0);
    Json(json!({
        "assets": asset_total,
        "personas": personas.len(),
        "runs": runs.len(),
        "spend_usd": total,
        "cap_usd": state.ctx.settings.budget_cap_usd,
        "by_kind": by_kind,
    }))
    .into_response()
}

/// Serve a file from the outputs folder (images/audio/video) for the web UI.
#[derive(Deserialize)]
struct UploadBody {
    /// File name (used only for its extension).
    name: Option<String>,
    /// The file as a data URL (data:image/png;base64,...) or bare base64.
    data: String,
    /// Optional media kind for the asset row: image, video, audio.
    kind: Option<String>,
}

/// Save a file attached in the app (an image, a clip, a voice clip) under
/// outputs/uploads/ and return its media URL and path, so it can be attached
/// as a reference to a generation or reused in any tool.
async fn api_upload(State(state): State<Arc<AppState>>, Json(body): Json<UploadBody>) -> Response {
    use base64::Engine as _;
    let raw = body.data.trim();
    let (mime, b64) = match raw.strip_prefix("data:") {
        Some(rest) => match rest.split_once(',') {
            Some((meta, payload)) => (meta.split(';').next().unwrap_or("application/octet-stream").to_string(), payload),
            None => return (StatusCode::BAD_REQUEST, "malformed data URL").into_response(),
        },
        None => ("application/octet-stream".to_string(), raw),
    };
    let ext = match mime.as_str() {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "video/mp4" => "mp4",
        "video/quicktime" => "mov",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/wav" | "audio/x-wav" => "wav",
        _ => match body.name.as_deref().and_then(|n| n.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())) {
            Some(e) if e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()) => leak(e),
            _ => return (StatusCode::BAD_REQUEST, "unsupported file type (images png/jpg/webp/gif, mp4/mov, mp3/wav)").into_response(),
        },
    };
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) else {
        return (StatusCode::BAD_REQUEST, "file data is not valid base64").into_response();
    };
    if bytes.is_empty() {
        return (StatusCode::BAD_REQUEST, "empty file").into_response();
    }
    let kind = body.kind.clone().unwrap_or_else(|| if mime.starts_with("video/") { "video".into() } else if mime.starts_with("audio/") { "audio".into() } else { "image".into() });
    let dir = state.ctx.paths.outputs().join("uploads");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("cannot create uploads folder: {e}")).into_response();
    }
    let id = format!("up_{}", uuid::Uuid::new_v4().simple());
    let path = dir.join(format!("{id}.{ext}"));
    if let Err(e) = std::fs::write(&path, &bytes) {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("cannot write upload: {e}")).into_response();
    }
    let path_s = path.to_string_lossy().to_string();
    let _ = state.ctx.store.insert_asset(&json!({
        "id": id, "run_id": Value::Null, "kind": kind, "path": path_s, "model": Value::Null,
        "prompt": body.name.clone().unwrap_or_else(|| "attached file".into()),
        "meta": json!({"capability": "upload", "mime": mime}).to_string(),
        "created_at": troupe_core::now(),
    }));
    Json(json!({
        "id": id,
        "path": path_s,
        "url": format!("/api/media/uploads/{id}.{ext}"),
        "data_url": format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)),
        "kind": kind, "mime": mime, "bytes": bytes.len(),
        "name": body.name,
    }))
    .into_response()
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Serve a character reference photo from the troupe home's `characters/`
/// folder (pack characters keep their refs there, outside outputs/). Same
/// segment rules as serve_media: plain [A-Za-z0-9._-] segments, no `..`, and
/// the resolved file must stay inside characters/.
async fn serve_character_media(State(state): State<Arc<AppState>>, Path(path): Path<String>) -> Response {
    let segments: Vec<String> = path.split('/').map(|seg| seg.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')).collect::<String>()).collect();
    if segments.is_empty() || segments.iter().any(|s| s.is_empty() || s == "." || s == "..") {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let root = state.ctx.paths.root.join("characters");
    let mut file = root.clone();
    for seg in &segments {
        file.push(seg);
    }
    let inside = match (root.canonicalize(), file.canonicalize()) {
        (Ok(r), Ok(f)) => f.starts_with(&r),
        _ => false,
    };
    if !inside || !file.is_file() {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    match std::fs::read(&file) {
        Ok(bytes) => {
            let ct = match file.extension().and_then(|e| e.to_str()).unwrap_or("") {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "gif" => "image/gif",
                _ => "application/octet-stream",
            };
            ([(axum::http::header::CONTENT_TYPE, ct)], bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

async fn serve_media(State(state): State<Arc<AppState>>, Path(path): Path<String>) -> Response {
    // Serve files under the outputs folder, including nested clip folders such
    // as `clips/margo/margo_happy_place_01/final.mp4`. Every path segment must
    // be plain [A-Za-z0-9._-]; ".", ".." and empty segments are refused, and
    // the resolved file must stay inside outputs.
    let segments: Vec<String> = path.split('/').map(|seg| seg.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')).collect::<String>()).collect();
    if segments.is_empty() || segments.iter().any(|s| s.is_empty() || s == "." || s == "..") {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let outputs = state.ctx.paths.outputs();
    let mut file = outputs.clone();
    for seg in &segments {
        file.push(seg);
    }
    let inside = match (outputs.canonicalize(), file.canonicalize()) {
        (Ok(o), Ok(f)) => f.starts_with(&o),
        _ => false,
    };
    if !inside || !file.is_file() {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    match std::fs::read(&file) {
        Ok(bytes) => {
            let ct = match file.extension().and_then(|e| e.to_str()).unwrap_or("") {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "mp4" => "video/mp4",
                "mp3" => "audio/mpeg",
                "wav" => "audio/wav",
                _ => "application/octet-stream",
            };
            ([(axum::http::header::CONTENT_TYPE, ct)], bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

/// Serve the web app on loopback and return the bound address.
pub async fn serve(state: Arc<AppState>, port: u16) -> Result<(SocketAddr, tokio::task::JoinHandle<()>)> {
    let addr = if state.lan { SocketAddr::from(([0, 0, 0, 0], port)) } else { SocketAddr::from(([127, 0, 0, 1], port)) };
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| TroupeError::internal(format!("cannot bind {addr}: {e}")))?;
    let bound = listener.local_addr().map_err(|e| TroupeError::internal(e.to_string()))?;
    // Write the OS-chosen port back so the host allow-list (which compares
    // against AppState's port) accepts the real Host header. Without this,
    // port 0 (desktop app, `troupe web --port 0`) 403s every request.
    state.port.store(bound.port(), std::sync::atomic::Ordering::SeqCst);
    // Automations and scheduled posts tick on this process's clock, once every
    // 30 seconds, through the registry (`automation.tick`, `social.tick`), so
    // the web app, the desktop window and the MCP server share both engines.
    {
        let tick_state = state.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            if tick_state.registry.get("automation.tick").is_some() {
                let _ = read_via(&tick_state.ctx, &tick_state.registry, "automation.tick", json!({}));
            }
            if tick_state.registry.get("social.tick").is_some() {
                let _ = read_via(&tick_state.ctx, &tick_state.registry, "social.tick", json!({}));
            }
        });
    }
    let app = router(state);
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok((bound, handle))
}
