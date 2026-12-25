//! Servidor HTTP compatível com a API v1 do RepoDeck.
//!
//! Mantém as mesmas rotas, códigos de status, formato `{"detail": ...}`,
//! autenticação local/remota e cabeçalhos de segurança da v1 Python.
#![forbid(unsafe_code)]

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, DefaultBodyLimit, Query, Request, State};
use axum::http::header::{
    CONTENT_SECURITY_POLICY, HOST, ORIGIN, REFERRER_POLICY, SET_COOKIE, WWW_AUTHENTICATE,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use repodeck_application::ports::SettingsStore;
use repodeck_application::service::AppService;
use repodeck_domain::errors::DomainError;
use repodeck_domain::models::{
    AuthStatus, CheckResponse, FlagResponse, HealthResponse, LogResponse, OkResponse,
    ProgressResponse, RollbackResponse, ScanResponse, SuggestResponse, TokenStatus, UpdateResponse,
};
use serde::Deserialize;
use serde_json::json;
use subtle::ConstantTimeEq;
use tower_http::compression::CompressionLayer;
use tower_http::services::ServeDir;

const REMOTE_COOKIE: &str = "repodeck_remote";
const LEGACY_REMOTE_COOKIE: &str = "ghreposync_remote";
const LEGACY_ALTDOWN_COOKIE: &str = "alldown_remote";
const CSP: &str = "default-src 'self'; object-src 'none'; base-uri 'none'; \
frame-ancestors 'none'; form-action 'self'; script-src 'self'; style-src 'self'; \
img-src 'self' data:; font-src 'self'; connect-src 'self'";

pub struct ServerState {
    pub service: Arc<AppService>,
    pub settings: Arc<dyn SettingsStore>,
}

impl ServerState {
    pub fn new(service: Arc<AppService>, settings: Arc<dyn SettingsStore>) -> Self {
        Self { service, settings }
    }
}

#[derive(Debug)]
struct ApiError(DomainError);

impl From<DomainError> for ApiError {
    fn from(value: DomainError) -> Self {
        Self(value)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.0.http_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut response = (status, Json(json!({"detail": self.0.to_string()}))).into_response();
        if let Some(retry_after) = self.0.retry_after()
            && let Ok(value) = HeaderValue::from_str(&retry_after.to_string())
        {
            response.headers_mut().insert("retry-after", value);
        }
        response
    }
}

fn parse_json<T>(
    body: Result<Json<T>, axum::extract::rejection::JsonRejection>,
) -> Result<T, ApiError> {
    body.map(|Json(value)| value)
        .map_err(|rejection| ApiError(DomainError::BadRequest(rejection.body_text())))
}

fn with_security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(
        "permissions-policy",
        HeaderValue::from_static("geolocation=(), camera=(), microphone=()"),
    );
    headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    response
}

fn request_host(headers: &HeaderMap) -> Option<String> {
    headers
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_ascii_lowercase())
}

fn host_name(host: &str) -> String {
    if let Some(rest) = host.strip_prefix('[')
        && let Some(end) = rest.find(']')
    {
        return rest[..end].to_string();
    }
    if let Some((name, _port)) = host.rsplit_once(':')
        && !name.contains(':')
    {
        return name.to_string();
    }
    host.to_string()
}

fn host_allowed(headers: &HeaderMap, allow_remote: bool) -> bool {
    if allow_remote {
        return true;
    }
    let Some(host) = request_host(headers) else {
        return false;
    };
    matches!(host_name(&host).as_str(), "127.0.0.1" | "localhost" | "::1")
}

fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(ORIGIN).and_then(|value| value.to_str().ok()) else {
        return true;
    };
    let Ok(parsed) = url::Url::parse(origin) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let Some(host_header) = request_host(headers) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host_part = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let netloc = match parsed.port() {
        Some(port) => format!("{host_part}:{port}"),
        None => host_part,
    };
    netloc.eq_ignore_ascii_case(&host_header)
}

/// Monta o endereço de bind, colocando IPv6 entre colchetes (ex.: `::1` →
/// `[::1]:8000`).
pub fn bind_addr(host: &str, port: u16) -> String {
    let host = host.trim();
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn is_local_client(extensions: &axum::http::Extensions) -> bool {
    let Some(ConnectInfo(addr)) = extensions.get::<ConnectInfo<SocketAddr>>() else {
        return true; // testes com oneshot não carregam ConnectInfo
    };
    let ip = addr.ip();
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_loopback(),
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|mapped| mapped.is_loopback())
        }
    }
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get("cookie")?.to_str().ok()?;
    for part in raw.split(';') {
        let Some((key, value)) = part.trim().split_once('=') else {
            continue;
        };
        if key.trim() == name {
            return Some(value.trim().to_string());
        }
    }
    None
}

fn token_matches(provided: &str, expected: &str) -> bool {
    if provided.is_empty() || expected.is_empty() || provided.len() != expected.len() {
        return false;
    }
    bool::from(provided.as_bytes().ct_eq(expected.as_bytes()))
}

pub fn remote_authorized(settings: &dyn SettingsStore, headers: &HeaderMap) -> bool {
    let expected = settings.remote_token();
    if expected.is_empty() {
        return false;
    }
    let mut provided = String::new();
    if let Some(auth) = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        && auth.len() >= 7
        && auth[..7].eq_ignore_ascii_case("bearer ")
    {
        provided = auth[7..].trim().to_string();
    }
    if provided.is_empty()
        && let Some(value) = headers
            .get("x-repodeck-token")
            .and_then(|value| value.to_str().ok())
    {
        provided = value.trim().to_string();
    }
    if provided.is_empty()
        && let Some(value) = headers
            .get("x-ghreposync-token")
            .and_then(|value| value.to_str().ok())
    {
        provided = value.trim().to_string();
    }
    if provided.is_empty()
        && let Some(value) = headers
            .get("x-alldown-token")
            .and_then(|value| value.to_str().ok())
    {
        provided = value.trim().to_string();
    }
    if provided.is_empty()
        && let Some(value) = cookie_value(headers, REMOTE_COOKIE)
    {
        provided = value;
    }
    if provided.is_empty()
        && let Some(value) = cookie_value(headers, LEGACY_REMOTE_COOKIE)
    {
        provided = value;
    }
    if provided.is_empty()
        && let Some(value) = cookie_value(headers, LEGACY_ALTDOWN_COOKIE)
    {
        provided = value;
    }
    token_matches(&provided, &expected)
}

async fn local_only(State(state): State<Arc<ServerState>>, req: Request, next: Next) -> Response {
    let allow_remote = state.settings.allow_remote().unwrap_or(false);
    if !host_allowed(req.headers(), allow_remote) {
        return with_security_headers(
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"detail": "Host não permitido."})),
            )
                .into_response(),
        );
    }
    let method = req.method().clone();
    let cross_site = req
        .headers()
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("cross-site"));
    let write_method = method != Method::GET && method != Method::HEAD && method != Method::OPTIONS;
    if cross_site || (write_method && !same_origin(req.headers())) {
        return with_security_headers(
            (
                StatusCode::FORBIDDEN,
                Json(json!({"detail": "Origem não permitida."})),
            )
                .into_response(),
        );
    }
    if allow_remote {
        if req.uri().path().starts_with("/api/")
            && req.uri().path() != "/api/auth"
            && !remote_authorized(state.settings.as_ref(), req.headers())
        {
            let mut response = (
                StatusCode::UNAUTHORIZED,
                Json(json!({"detail": "Autenticacao remota necessaria."})),
            )
                .into_response();
            response
                .headers_mut()
                .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
            return with_security_headers(response);
        }
    } else if !is_local_client(req.extensions()) {
        return with_security_headers(
            (
                StatusCode::FORBIDDEN,
                Json(json!({"detail": "API disponível apenas localmente."})),
            )
                .into_response(),
        );
    }
    let response = next.run(req).await;
    with_security_headers(response)
}

#[derive(Debug, Deserialize)]
struct PathQuery {
    path: String,
}

#[derive(Debug, Deserialize)]
struct SuggestQuery {
    q: String,
}

#[derive(Debug, Deserialize)]
struct UpdateBody {
    path: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct MapBody {
    path: String,
    name: String,
    url: String,
    #[serde(default)]
    branch: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ModeBody {
    path: String,
    zip_only: bool,
}

#[derive(Debug, Deserialize)]
struct BackupBody {
    path: String,
    backup: bool,
}

#[derive(Debug, Deserialize)]
struct TokenBody {
    token: String,
}

#[derive(Debug, Deserialize)]
struct AuthBody {
    token: String,
}

fn check_len(value: &str, min: usize, max: usize, field: &str) -> Result<(), ApiError> {
    if value.len() < min || value.len() > max {
        return Err(ApiError(DomainError::BadRequest(format!(
            "{field} inválido."
        ))));
    }
    Ok(())
}

async fn api_health(State(state): State<Arc<ServerState>>) -> Json<HealthResponse> {
    Json(state.service.health())
}

async fn api_auth_status(
    State(state): State<Arc<ServerState>>,
    headers: HeaderMap,
) -> Result<Json<AuthStatus>, ApiError> {
    let remote = state.settings.allow_remote()?;
    let authenticated = if remote {
        remote_authorized(state.settings.as_ref(), &headers)
    } else {
        true
    };
    Ok(Json(AuthStatus {
        remote,
        authenticated,
    }))
}

async fn api_remote_login(
    State(state): State<Arc<ServerState>>,
    headers: HeaderMap,
    body: Result<Json<AuthBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Response, ApiError> {
    let body = parse_json(body)?;
    if !state.settings.allow_remote()? {
        return Err(ApiError(DomainError::BadRequest(
            "Modo remoto desligado: login não é necessário.".into(),
        )));
    }
    let expected = state.settings.remote_token();
    if !token_matches(&body.token, &expected) {
        return Err(ApiError(DomainError::InvalidToken(
            "Token remoto inválido.".into(),
        )));
    }
    let secure = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("https"));
    let cookie = format!(
        "{REMOTE_COOKIE}={expected}; HttpOnly; SameSite=Strict; Path=/{}{}",
        if secure { "; Secure" } else { "" },
        ""
    );
    let mut response = Json(json!({"ok": true})).into_response();
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(SET_COOKIE, value);
    }
    Ok(response)
}

async fn api_scan(
    State(state): State<Arc<ServerState>>,
    Query(query): Query<PathQuery>,
) -> Result<Json<ScanResponse>, ApiError> {
    Ok(Json(state.service.scan(&query.path).await?))
}

async fn api_check(
    State(state): State<Arc<ServerState>>,
    Query(query): Query<PathQuery>,
) -> Result<Json<CheckResponse>, ApiError> {
    Ok(Json(state.service.check(&query.path).await?))
}

async fn api_map(
    State(state): State<Arc<ServerState>>,
    body: Result<Json<MapBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<OkResponse>, ApiError> {
    let body = parse_json(body)?;
    check_len(&body.path, 1, 4096, "path")?;
    check_len(&body.name, 1, 255, "name")?;
    check_len(&body.url, 1, 2048, "url")?;
    if let Some(branch) = &body.branch {
        check_len(branch, 0, 255, "branch")?;
    }
    Ok(Json(
        state
            .service
            .map(&body.path, &body.name, &body.url, body.branch.as_deref())
            .await?,
    ))
}

async fn api_mode(
    State(state): State<Arc<ServerState>>,
    body: Result<Json<ModeBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<FlagResponse>, ApiError> {
    let body = parse_json(body)?;
    check_len(&body.path, 1, 4096, "path")?;
    Ok(Json(state.service.set_mode(&body.path, body.zip_only)?))
}

async fn api_backup(
    State(state): State<Arc<ServerState>>,
    body: Result<Json<BackupBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<FlagResponse>, ApiError> {
    let body = parse_json(body)?;
    check_len(&body.path, 1, 4096, "path")?;
    Ok(Json(state.service.set_backup(&body.path, body.backup)?))
}

async fn api_update(
    State(state): State<Arc<ServerState>>,
    body: Result<Json<UpdateBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<UpdateResponse>, ApiError> {
    let body = parse_json(body)?;
    check_len(&body.path, 1, 4096, "path")?;
    check_len(&body.name, 1, 255, "name")?;
    Ok(Json(
        state
            .service
            .update_artifact(&body.path, &body.name)
            .await?,
    ))
}

async fn api_rollback(
    State(state): State<Arc<ServerState>>,
    body: Result<Json<UpdateBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<RollbackResponse>, ApiError> {
    let body = parse_json(body)?;
    check_len(&body.path, 1, 4096, "path")?;
    check_len(&body.name, 1, 255, "name")?;
    Ok(Json(state.service.rollback(&body.path, &body.name).await?))
}

async fn api_suggest(
    State(state): State<Arc<ServerState>>,
    Query(query): Query<SuggestQuery>,
) -> Result<Json<SuggestResponse>, ApiError> {
    Ok(Json(state.service.suggest(&query.q).await?))
}

async fn api_token_get(State(state): State<Arc<ServerState>>) -> Json<TokenStatus> {
    Json(state.service.token_status().await)
}

async fn api_token_set(
    State(state): State<Arc<ServerState>>,
    body: Result<Json<TokenBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<OkResponse>, ApiError> {
    let body = parse_json(body)?;
    check_len(&body.token, 1, 255, "token")?;
    Ok(Json(state.service.set_token(&body.token).await?))
}

async fn api_token_delete(
    State(state): State<Arc<ServerState>>,
) -> Result<Json<OkResponse>, ApiError> {
    Ok(Json(state.service.delete_token().await?))
}

async fn api_progress(State(state): State<Arc<ServerState>>) -> Json<ProgressResponse> {
    Json(state.service.progress_current())
}

async fn api_log(State(state): State<Arc<ServerState>>) -> Json<LogResponse> {
    Json(state.service.log_lines())
}

async fn index() -> Response {
    match tokio::fs::read_to_string("static/index.html").await {
        Ok(html) => Html(html).into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "index.html não encontrado").into_response(),
    }
}

async fn openapi_snapshot() -> Response {
    match tokio::fs::read("static/contract/openapi.json").await {
        Ok(bytes) => (
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            bytes,
        )
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "{}").into_response(),
    }
}

pub fn build_router(state: Arc<ServerState>) -> Router {
    Router::new()
        .route("/api/health", get(api_health))
        .route("/api/auth", get(api_auth_status).post(api_remote_login))
        .route("/api/scan", get(api_scan))
        .route("/api/check", get(api_check))
        .route("/api/map", post(api_map))
        .route("/api/mode", post(api_mode))
        .route("/api/backup", post(api_backup))
        .route("/api/update", post(api_update))
        .route("/api/rollback", post(api_rollback))
        .route("/api/suggest", get(api_suggest))
        .route(
            "/api/token",
            get(api_token_get)
                .post(api_token_set)
                .delete(api_token_delete),
        )
        .route("/api/progress", get(api_progress))
        .route("/api/log", get(api_log))
        .route("/", get(index))
        .route("/openapi.json", get(openapi_snapshot))
        .nest_service("/static", ServeDir::new("static"))
        .layer(DefaultBodyLimit::max(1024 * 1024))
        .layer(CompressionLayer::new().gzip(true))
        .with_state(state.clone())
        .layer(middleware::from_fn_with_state(state, local_only))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    use async_trait::async_trait;
    use axum::body::Body;
    use axum::http::Request as HttpRequest;
    use repodeck_adapters::scanner::FsDiscovery;
    use repodeck_adapters::settings::FsSettings;
    use repodeck_adapters::state::FsStateStore;
    use repodeck_application::ports::{
        ArtifactUpdater, GitHubClient, RollbackResult, SettingsStore, UpdateArtifactResult,
    };
    use repodeck_application::{AppService, LogBus, ProgressBus};
    use repodeck_domain::models::{RemoteCommit, Suggestion, TokenStatus, UpdateStats};
    use tower::ServiceExt;

    struct FakeGitHub {
        commit: RemoteCommit,
        default_branch: Option<String>,
        suggestions: Vec<Suggestion>,
        invalid_token: bool,
        rate_limited: bool,
    }

    impl FakeGitHub {
        fn new(sha: &str) -> Self {
            Self {
                commit: RemoteCommit {
                    remote_sha: sha.to_string(),
                    remote_date: Some("2026-01-01T00:00:00Z".into()),
                    remote_message: "msg".into(),
                    release_tag: None,
                    source: "branch".into(),
                    zipball_url: format!("https://codeload.github.com/acme/widget/zip/{sha}"),
                    canonical_url: None,
                },
                default_branch: Some("main".into()),
                suggestions: vec![Suggestion {
                    full_name: Some("acme/widget".into()),
                    url: Some("https://github.com/acme/widget".into()),
                    stars: 7,
                    description: Some("widget".into()),
                }],
                invalid_token: false,
                rate_limited: false,
            }
        }
    }

    #[async_trait]
    impl GitHubClient for FakeGitHub {
        async fn fetch_remote(
            &self,
            _owner: &str,
            _repo: &str,
            _branch: &str,
        ) -> Result<RemoteCommit, DomainError> {
            if self.invalid_token {
                return Err(DomainError::InvalidToken("token inválido".into()));
            }
            if self.rate_limited {
                return Err(DomainError::rate_limited("rate limit", 42));
            }
            Ok(self.commit.clone())
        }
        async fn repo_default_branch(
            &self,
            _owner: &str,
            _repo: &str,
        ) -> Result<Option<String>, DomainError> {
            Ok(self.default_branch.clone())
        }
        async fn repo_full_name_by_id(&self, _rid: &str) -> Result<Option<String>, DomainError> {
            Ok(None)
        }
        async fn suggest_repos(
            &self,
            query: &str,
            _limit: usize,
        ) -> Result<Vec<Suggestion>, DomainError> {
            if query.len() < 2 {
                return Err(DomainError::BadRequest("Busca muito curta.".into()));
            }
            Ok(self.suggestions.clone())
        }
        async fn token_status(&self) -> TokenStatus {
            TokenStatus {
                configured: false,
                ..TokenStatus::default()
            }
        }
        async fn invalidate_remote(&self, _owner: &str, _repo: &str, _branch: &str) {}
        async fn invalidate_clients(&self) {}
    }

    struct FakeUpdater {
        fail_update: bool,
    }

    #[async_trait]
    impl ArtifactUpdater for FakeUpdater {
        async fn update_one(
            &self,
            base: &Path,
            name: &str,
            _owner: &str,
            _repo: &str,
            _branch: &str,
            _zip_url: &str,
            _remote_sha: &str,
            _token: &str,
            _make_backup: bool,
        ) -> Result<UpdateArtifactResult, DomainError> {
            if self.fail_update {
                return Err(DomainError::Io("disco cheio".into()));
            }
            Ok(UpdateArtifactResult {
                name: name.to_string(),
                backup: Some(format!("{name}.bak-20260101-000000")),
                path: base.join(name).to_string_lossy().to_string(),
                old_bytes: Some(10),
                new_bytes: Some(20),
                stats: UpdateStats {
                    remote_sha: Some("abc".into()),
                    download_bytes: Some(20),
                    download_secs: Some(2.0),
                },
            })
        }
        async fn update_zip_only(
            &self,
            base: &Path,
            name: &str,
            _zip_url: &str,
            _remote_sha: &str,
            _token: &str,
            _make_backup: bool,
        ) -> Result<UpdateArtifactResult, DomainError> {
            Ok(UpdateArtifactResult {
                name: name.to_string(),
                backup: None,
                path: base
                    .join(format!("{name}.zip"))
                    .to_string_lossy()
                    .to_string(),
                old_bytes: Some(4),
                new_bytes: Some(10),
                stats: UpdateStats {
                    remote_sha: Some("abc".into()),
                    download_bytes: Some(10),
                    download_secs: Some(1.0),
                },
            })
        }
        async fn rollback_one(
            &self,
            base: &Path,
            name: &str,
            zip_only: Option<bool>,
        ) -> Result<RollbackResult, DomainError> {
            Ok(RollbackResult {
                name: name.to_string(),
                restored_from: base
                    .join(format!("{name}.bak-20260101-000000"))
                    .to_string_lossy()
                    .to_string(),
                path: base.join(name).to_string_lossy().to_string(),
                zip_only: zip_only.unwrap_or(false),
            })
        }
        fn recover_pending(
            &self,
            _base: &Path,
            _name: Option<&str>,
            _min_age_seconds: f64,
        ) -> Vec<String> {
            Vec::new()
        }
    }

    struct TestApp {
        router: Router,
        _root: tempfile::TempDir,
        base: PathBuf,
        env_file: PathBuf,
        settings: Arc<dyn SettingsStore>,
        service: Arc<AppService>,
    }

    fn test_app(env_content: &str, fake: FakeGitHub) -> TestApp {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join("repos");
        std::fs::create_dir_all(&base).unwrap();
        let env_file = root.path().join(".env");
        std::fs::write(&env_file, env_content).unwrap();
        let settings: Arc<dyn SettingsStore> = Arc::new(FsSettings::new(&env_file));
        let state_store = Arc::new(FsStateStore::new());
        let discovery = Arc::new(FsDiscovery::new(state_store.clone()));
        let progress = Arc::new(ProgressBus::new());
        let log = Arc::new(LogBus::new(300, None));
        let github = Arc::new(fake);
        let updater = Arc::new(FakeUpdater { fail_update: false });
        let service = Arc::new(AppService::new(
            state_store,
            discovery,
            github,
            updater,
            settings.clone(),
            progress,
            log,
            "2.0.0-test",
        ));
        let server_state = Arc::new(ServerState::new(service.clone(), settings.clone()));
        let router = build_router(server_state);
        TestApp {
            router,
            _root: root,
            base,
            env_file,
            settings,
            service,
        }
    }

    async fn call(
        app: &TestApp,
        method: Method,
        uri: &str,
        body: Option<serde_json::Value>,
        headers: &[(&str, &str)],
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut builder = HttpRequest::builder().method(method).uri(uri);
        let mut has_content_type = false;
        let mut has_host = false;
        for (name, value) in headers {
            if name.eq_ignore_ascii_case("content-type") {
                has_content_type = true;
            }
            if name.eq_ignore_ascii_case("host") {
                has_host = true;
            }
            builder = builder.header(*name, *value);
        }
        if !has_host {
            builder = builder.header("host", "127.0.0.1:8000");
        }
        let body = match body {
            Some(value) => {
                if !has_content_type {
                    builder = builder.header("content-type", "application/json");
                }
                Body::from(serde_json::to_vec(&value).unwrap())
            }
            None => Body::empty(),
        };
        let response = app
            .router
            .clone()
            .oneshot(builder.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        (status, headers, bytes)
    }

    fn json_body(bytes: &[u8]) -> serde_json::Value {
        serde_json::from_slice(bytes).unwrap()
    }

    fn scan_uri(base: &Path) -> String {
        let encoded: String =
            url::form_urlencoded::byte_serialize(base.to_string_lossy().as_bytes()).collect();
        format!("/api/scan?path={encoded}")
    }

    fn check_uri(base: &Path) -> String {
        let encoded: String =
            url::form_urlencoded::byte_serialize(base.to_string_lossy().as_bytes()).collect();
        format!("/api/check?path={encoded}")
    }

    #[tokio::test]
    async fn health_headers_and_host_rejection() {
        let app = test_app("", FakeGitHub::new("abc"));
        let (status, headers, body) = call(&app, Method::GET, "/api/health", None, &[]).await;
        assert_eq!(status, StatusCode::OK);
        let payload = json_body(&body);
        assert_eq!(
            payload,
            serde_json::json!({"ok": true, "service": "RepoDeck", "version": "2.0.0-test"})
        );
        assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
        assert_eq!(headers.get("x-frame-options").unwrap(), "DENY");
        assert!(headers.get("content-security-policy").is_some());

        let (status, _, body) = call(
            &app,
            Method::GET,
            "/api/health",
            None,
            &[("host", "evil.example")],
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json_body(&body)["detail"], "Host não permitido.");
    }

    #[tokio::test]
    async fn csrf_bloqueia_get_cross_site_e_json_invalido_tem_detail() {
        let app = test_app("", FakeGitHub::new("abc"));
        let (status, _, body) = call(
            &app,
            Method::GET,
            "/api/health",
            None,
            &[("sec-fetch-site", "cross-site")],
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(json_body(&body)["detail"], "Origem não permitida.");

        let request = HttpRequest::builder()
            .method(Method::POST)
            .uri("/api/map")
            .header("host", "127.0.0.1:8000")
            .header("content-type", "application/json")
            .body(Body::from("{"))
            .unwrap();
        let response = app.router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(json_body(&bytes)["detail"].is_string());
    }

    #[tokio::test]
    async fn scan_map_mode_backup_flow() {
        let app = test_app("", FakeGitHub::new("abc"));
        std::fs::create_dir_all(app.base.join("acme__widget")).unwrap();
        std::fs::create_dir_all(app.base.join("solto")).unwrap();
        let (status, _, body) = call(&app, Method::GET, &scan_uri(&app.base), None, &[]).await;
        assert_eq!(status, StatusCode::OK);
        let payload = json_body(&body);
        let items = payload["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        let widget = items.iter().find(|i| i["name"] == "acme__widget").unwrap();
        assert_eq!(widget["mapped"], true);
        assert_eq!(widget["owner"], "acme");
        let solto = items.iter().find(|i| i["name"] == "solto").unwrap();
        assert_eq!(solto["mapped"], false);

        let (status, _, body) = call(
            &app,
            Method::POST,
            "/api/map",
            Some(
                json!({"path": app.base, "name": "solto", "url": "https://github.com/acme/solto"}),
            ),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json_body(&body)["ok"], true);

        let (status, _, body) = call(
            &app,
            Method::POST,
            "/api/mode",
            Some(json!({"path": app.base, "zip_only": true})),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            json_body(&body),
            json!({"ok": true, "zip_only": true, "backup": null})
        );

        let (status, _, body) = call(
            &app,
            Method::POST,
            "/api/backup",
            Some(json!({"path": app.base, "backup": false})),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            json_body(&body),
            json!({"ok": true, "zip_only": null, "backup": false})
        );

        let (_, _, body) = call(&app, Method::GET, &scan_uri(&app.base), None, &[]).await;
        let payload = json_body(&body);
        assert_eq!(payload["zip_only"], true);
        assert_eq!(payload["backup"], false);
        let solto = payload["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "solto")
            .unwrap()
            .clone();
        assert_eq!(solto["mapped"], true);
    }

    #[tokio::test]
    async fn check_contract_rename_and_last_check() {
        let mut fake = FakeGitHub::new("abc123");
        fake.commit.canonical_url = Some("https://github.com/newowner/widget".into());
        let app = test_app("", fake);
        std::fs::create_dir_all(app.base.join("widget")).unwrap();
        let (status, _, _body) = call(
            &app,
            Method::POST,
            "/api/map",
            Some(json!({"path": app.base, "name": "widget", "url": "https://github.com/acme/widget"})),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, body) = call(&app, Method::GET, &check_uri(&app.base), None, &[]).await;
        assert_eq!(status, StatusCode::OK);
        let payload = json_body(&body);
        let item = &payload["items"][0];
        assert_eq!(item["remote_sha"], "abc123");
        assert_eq!(item["source"], "branch");
        assert_eq!(item["behind"], true);
        assert_eq!(item["github_url"], "https://github.com/newowner/widget");
        assert_eq!(item["owner"], "newowner");
        assert_eq!(item["error"], serde_json::Value::Null);
        let (_, _, body) = call(&app, Method::GET, &scan_uri(&app.base), None, &[]).await;
        let payload = json_body(&body);
        assert!(payload["items"][0]["last_check"].is_string());
    }

    #[tokio::test]
    async fn update_rollback_suggest_and_errors() {
        let app = test_app("", FakeGitHub::new("abc123"));
        std::fs::create_dir_all(app.base.join("acme__widget")).unwrap();
        let (status, _, body) = call(
            &app,
            Method::POST,
            "/api/update",
            Some(json!({"path": app.base, "name": "acme__widget"})),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let payload = json_body(&body);
        assert_eq!(payload["ok"], true);
        assert_eq!(payload["remote_sha"], "abc123");
        assert_eq!(payload["download_bytes"], 20);
        assert_eq!(payload["speed_bps"], 10.0);

        let (status, _, body) = call(
            &app,
            Method::POST,
            "/api/rollback",
            Some(json!({"path": app.base, "name": "acme__widget"})),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json_body(&body)["ok"], true);

        let (status, _, body) = call(&app, Method::GET, "/api/suggest?q=widget", None, &[]).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json_body(&body)["items"][0]["full_name"], "acme/widget");
        let (status, _, _) = call(&app, Method::GET, "/api/suggest?q=a", None, &[]).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, _, body) = call(
            &app,
            Method::POST,
            "/api/update",
            Some(json!({"path": app.base, "name": "nao_existe"})),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            json_body(&body)["detail"]
                .as_str()
                .unwrap()
                .contains("não mapeado")
        );
    }

    #[tokio::test]
    async fn remote_auth_headers_legacy_cookie_and_login() {
        let app = test_app(
            "REPODECK_ALLOW_REMOTE=1\nREPODECK_REMOTE_TOKEN=segredo-remoto-1234\n",
            FakeGitHub::new("abc"),
        );
        let (status, headers, _) = call(&app, Method::GET, "/api/health", None, &[]).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(headers.get("www-authenticate").unwrap(), "Bearer");

        let (status, _, _) = call(
            &app,
            Method::GET,
            "/api/health",
            None,
            &[("x-repodeck-token", "segredo-remoto-1234")],
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, _, _) = call(
            &app,
            Method::GET,
            "/api/health",
            None,
            &[("cookie", "alldown_remote=segredo-remoto-1234")],
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, _, body) = call(
            &app,
            Method::POST,
            "/api/auth",
            Some(json!({"token": "errado"})),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(json_body(&body)["detail"], "Token remoto inválido.");

        let (status, headers, body) = call(
            &app,
            Method::POST,
            "/api/auth",
            Some(json!({"token": "segredo-remoto-1234"})),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json_body(&body), json!({"ok": true}));
        let cookie = headers.get("set-cookie").unwrap().to_str().unwrap();
        assert!(cookie.contains("repodeck_remote=segredo-remoto-1234"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("SameSite=Strict"));

        let (status, _, body) = call(&app, Method::GET, "/api/auth", None, &[]).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            json_body(&body),
            json!({"remote": true, "authenticated": false})
        );
    }

    #[tokio::test]
    async fn token_endpoints_do_not_echo_token() {
        let app = test_app(
            "REPODECK_PORT=8000\nGITHUB_TOKEN=\n",
            FakeGitHub::new("abc"),
        );
        let (status, _, body) = call(
            &app,
            Method::POST,
            "/api/token",
            Some(json!({"token": "ghp_abc123"})),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_str_not_contains(&body, "ghp_abc123");
        assert_eq!(json_body(&body), json!({"ok": true}));
        assert_eq!(app.settings.github_token(), "ghp_abc123");
        let text = std::fs::read_to_string(&app.env_file).unwrap();
        assert!(text.contains("GITHUB_TOKEN=ghp_abc123"));
        assert!(text.contains("REPODECK_PORT=8000"));

        let (status, _, body) = call(&app, Method::DELETE, "/api/token", None, &[]).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json_body(&body), json!({"ok": true}));
        assert_eq!(app.settings.github_token(), "");
        let _ = app.service.health();
    }

    fn assert_str_not_contains(bytes: &[u8], needle: &str) {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains(needle), "resposta vazou {needle}: {text}");
    }
    #[test]
    fn ipv6_origin_and_bind_addr_are_bracketed() {
        let mut headers = HeaderMap::new();
        headers.insert(HOST, HeaderValue::from_static("[::1]:8000"));
        headers.insert(ORIGIN, HeaderValue::from_static("http://[::1]:8000"));
        assert!(same_origin(&headers));
        headers.insert(ORIGIN, HeaderValue::from_static("http://[::1]:8001"));
        assert!(!same_origin(&headers));
        assert_eq!(bind_addr("::1", 8000), "[::1]:8000");
        assert_eq!(bind_addr("127.0.0.1", 8000), "127.0.0.1:8000");
        assert_eq!(bind_addr("localhost", 8000), "localhost:8000");
    }
}
