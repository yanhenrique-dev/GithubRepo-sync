use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use regex::Regex;
use repodeck_application::ports::{GitHubClient, SettingsStore};
use repodeck_domain::errors::DomainError;
use repodeck_domain::models::{RemoteCommit, Suggestion, TokenStatus};
use repodeck_domain::validation::{quote_branch, validate_owner_repo};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, USER_AGENT};
use reqwest::redirect::Policy;
use reqwest::{Client, Response, StatusCode};
use serde_json::Value;

const TTL: Duration = Duration::from_secs(600);
const CACHE_MAX_ENTRIES: usize = 512;
const RATE_TTL: Duration = Duration::from_secs(60);
const BRANCH_TTL: Duration = Duration::from_secs(3600);
pub const RATE_LIMIT_MSG: &str = "Rate limit do GitHub atingido (60 consultas por hora sem token). \
Configure um token em Preferências → Conexão com o GitHub ou aguarde o reset da cota.";

fn cache_put<T: Clone>(
    cache: &mut HashMap<String, (Instant, T)>,
    key: String,
    value: (Instant, T),
    limit: usize,
) {
    if cache.contains_key(&key) {
        cache.remove(&key);
    } else if cache.len() >= limit
        && let Some(oldest) = cache
            .iter()
            .min_by_key(|(_, (stamp, _))| *stamp)
            .map(|(key, _)| key.clone())
    {
        cache.remove(&oldest);
    }
    cache.insert(key, value);
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn retry_after(headers: &HeaderMap, default: u64) -> u64 {
    if let Some(raw) = headers
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()))
        && let Ok(parsed) = raw.parse::<u64>()
    {
        return parsed.clamp(1, 3600);
    }
    if let Some(raw) = headers
        .get("x-ratelimit-reset")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| value.chars().all(|c| c.is_ascii_digit()))
        && let Ok(reset) = raw.parse::<i64>()
    {
        return (reset - now_unix()).clamp(1, 3600) as u64;
    }
    default
}

fn shorten(text: Option<&str>, limit: usize) -> Option<String> {
    let text = text?.trim();
    if text.is_empty() {
        return Some(String::new());
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return Some(text.to_string());
    }
    let head: String = chars.into_iter().take(limit).collect();
    let trimmed = match head.rfind(' ') {
        Some(pos) => head[..pos].to_string(),
        None => head,
    };
    Some(format!("{trimmed}…"))
}

fn suggest_item(it: &Value) -> Suggestion {
    Suggestion {
        full_name: it
            .get("full_name")
            .and_then(Value::as_str)
            .map(ToString::to_string),
        url: it
            .get("html_url")
            .and_then(Value::as_str)
            .map(ToString::to_string),
        stars: it
            .get("stargazers_count")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        description: shorten(it.get("description").and_then(Value::as_str), 120),
    }
}

fn canonical_from_url(final_url: &reqwest::Url) -> Option<(String, String)> {
    let path = final_url.path();
    let re = Regex::new(r"^/repos/([^/]+)/([^/]+)(?:/|$)").unwrap();
    if let Some(caps) = re.captures(path) {
        let owner = caps.get(1)?.as_str();
        let repo = caps.get(2)?.as_str().trim_end_matches(".git");
        return Some((owner.to_string(), repo.to_string()));
    }
    None
}

fn id_from_url(final_url: &reqwest::Url) -> Option<String> {
    let re = Regex::new(r"^/repositories/(\d+)(?:/|$)").unwrap();
    re.captures(final_url.path())
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string())
}

pub struct ReqwestGitHubClient {
    api_base: String,
    codeload_base: String,
    http: Client,
    settings: Arc<dyn SettingsStore>,
    cache: Mutex<HashMap<String, (Instant, RemoteCommit)>>,
    branch_cache: Mutex<HashMap<String, (Instant, Option<String>)>>,
    rate_cache: Mutex<Option<(Instant, TokenStatus)>>,
}

impl ReqwestGitHubClient {
    pub fn new(settings: Arc<dyn SettingsStore>) -> Self {
        Self::with_api_base(settings, "https://api.github.com")
    }

    pub fn with_api_base(settings: Arc<dyn SettingsStore>, api_base: impl Into<String>) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(20))
            .redirect(Policy::limited(10))
            .build()
            .expect("reqwest client");
        Self {
            api_base: api_base.into().trim_end_matches('/').to_string(),
            codeload_base: "https://codeload.github.com".to_string(),
            http,
            settings,
            cache: Mutex::new(HashMap::new()),
            branch_cache: Mutex::new(HashMap::new()),
            rate_cache: Mutex::new(None),
        }
    }

    pub fn with_bases(
        settings: Arc<dyn SettingsStore>,
        api_base: impl Into<String>,
        codeload_base: impl Into<String>,
    ) -> Self {
        let mut client = Self::with_api_base(settings, api_base);
        client.codeload_base = codeload_base.into().trim_end_matches('/').to_string();
        client
    }

    fn headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/vnd.github+json"),
        );
        headers.insert(USER_AGENT, HeaderValue::from_static("repodeck"));
        let token = self.settings.github_token();
        if !token.is_empty()
            && let Ok(value) = HeaderValue::from_str(&format!("Bearer {token}"))
        {
            headers.insert(AUTHORIZATION, value);
        }
        headers
    }

    fn network_error(err: reqwest::Error) -> DomainError {
        if err.is_timeout() {
            DomainError::RemoteTimeout("Tempo esgotado consultando GitHub.".into())
        } else {
            DomainError::RemoteFailed(format!("Falha de rede ao consultar GitHub: {err}"))
        }
    }

    async fn response_text_lower(response: Response) -> String {
        response
            .text()
            .await
            .unwrap_or_default()
            .to_ascii_lowercase()
    }

    async fn suggest_exact(&self, q: &str) -> Vec<Suggestion> {
        let Some((owner, repo)) = q.trim().split_once('/') else {
            return Vec::new();
        };
        let owner = owner.trim();
        let repo = repo.trim();
        if owner.is_empty()
            || repo.is_empty()
            || validate_owner_repo(owner, "owner").is_err()
            || validate_owner_repo(repo, "repo").is_err()
        {
            return Vec::new();
        }
        let url = format!("{}/repos/{owner}/{repo}", self.api_base);
        match self.http.get(url).headers(self.headers()).send().await {
            Ok(response) if response.status() == StatusCode::OK => {
                match response.json::<Value>().await {
                    Ok(payload) if payload.is_object() => vec![suggest_item(&payload)],
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }
}

#[async_trait]
impl GitHubClient for ReqwestGitHubClient {
    async fn fetch_remote(
        &self,
        owner: &str,
        repo: &str,
        branch: &str,
    ) -> Result<RemoteCommit, DomainError> {
        validate_owner_repo(owner, "owner")?;
        validate_owner_repo(repo, "repo")?;
        let branch_q = quote_branch(branch)?;
        let key = format!("{owner}/{repo}@{branch}");
        if let Some((stamp, remote)) = self
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned()
            && stamp.elapsed() < TTL
        {
            return Ok(remote);
        }
        let url = format!("{}/repos/{owner}/{repo}/commits/{branch_q}", self.api_base);
        let response = self
            .http
            .get(url)
            .headers(self.headers())
            .send()
            .await
            .map_err(Self::network_error)?;
        let status = response.status();
        let final_url = response.url().clone();
        if matches!(
            status,
            StatusCode::NOT_FOUND | StatusCode::UNPROCESSABLE_ENTITY
        ) {
            return Err(DomainError::RemoteBranchMissing(format!(
                "Repo ou branch não existe: {key}"
            )));
        }
        if status == StatusCode::UNAUTHORIZED {
            return Err(DomainError::InvalidToken(
                "Token do GitHub inválido. Verifique em Preferências.".into(),
            ));
        }
        if status == StatusCode::TOO_MANY_REQUESTS {
            return Err(DomainError::rate_limited(
                RATE_LIMIT_MSG,
                retry_after(response.headers(), 60),
            ));
        }
        if status == StatusCode::FORBIDDEN {
            let retry = retry_after(response.headers(), 60);
            let body = Self::response_text_lower(response).await;
            if body.contains("rate limit") {
                return Err(DomainError::rate_limited(RATE_LIMIT_MSG, retry));
            }
            return Err(DomainError::RemoteFailed(
                "Acesso negado pela API do GitHub (403).".into(),
            ));
        }
        if !status.is_success() {
            return Err(DomainError::RemoteFailed(format!("HTTP {status}")));
        }
        let commit: Value = response.json().await.map_err(Self::network_error)?;
        let remote_sha = commit
            .get("sha")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                DomainError::BadRequest(format!("Resposta inválida do GitHub: {key}"))
            })?;
        let commit_meta = commit.get("commit");
        let author = commit_meta.and_then(|meta| meta.get("author"));
        let remote_date = author
            .and_then(|author| author.get("date"))
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let message = commit_meta
            .and_then(|meta| meta.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let remote_message: String = message.chars().take(120).collect();

        let mut canonical = canonical_from_url(&final_url);
        if canonical.is_none()
            && let Some(id) = id_from_url(&final_url)
            && let Ok(Some(full)) = self.repo_full_name_by_id(&id).await
            && let Some((o, r)) = full.split_once('/')
        {
            canonical = Some((o.to_string(), r.to_string()));
        }
        let mut zip_owner = owner.to_string();
        let mut zip_repo = repo.to_string();
        let mut canonical_url = None;
        if let Some((canon_owner, canon_repo)) = &canonical {
            zip_owner = canon_owner.clone();
            zip_repo = canon_repo.clone();
            if !canon_owner.eq_ignore_ascii_case(owner) || !canon_repo.eq_ignore_ascii_case(repo) {
                canonical_url = Some(format!("https://github.com/{canon_owner}/{canon_repo}"));
            }
        }
        let remote = RemoteCommit {
            remote_sha: remote_sha.to_string(),
            remote_date,
            remote_message,
            release_tag: None,
            source: "branch".into(),
            zipball_url: format!(
                "{}/{zip_owner}/{zip_repo}/zip/{remote_sha}",
                self.codeload_base
            ),
            canonical_url,
        };
        cache_put(
            &mut self.cache.lock().unwrap_or_else(|e| e.into_inner()),
            key,
            (Instant::now(), remote.clone()),
            CACHE_MAX_ENTRIES,
        );
        Ok(remote)
    }

    async fn repo_default_branch(
        &self,
        owner: &str,
        repo: &str,
    ) -> Result<Option<String>, DomainError> {
        validate_owner_repo(owner, "owner")?;
        validate_owner_repo(repo, "repo")?;
        let key = format!("{owner}/{repo}");
        if let Some((stamp, value)) = self
            .branch_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned()
            && stamp.elapsed() < BRANCH_TTL
        {
            return Ok(value);
        }
        let mut out: Option<String> = None;

        let url = format!("{}/repos/{owner}/{repo}", self.api_base);
        let cacheable = match self.http.get(url).headers(self.headers()).send().await {
            Ok(response) => {
                let status = response.status();
                if status == StatusCode::OK
                    && let Ok(payload) = response.json::<Value>().await
                {
                    out = payload
                        .get("default_branch")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string);
                }
                matches!(status, StatusCode::OK | StatusCode::NOT_FOUND)
            }
            Err(_) => return Ok(None),
        };
        if cacheable {
            cache_put(
                &mut self.branch_cache.lock().unwrap_or_else(|e| e.into_inner()),
                key,
                (Instant::now(), out.clone()),
                CACHE_MAX_ENTRIES,
            );
        }
        Ok(out)
    }

    async fn repo_full_name_by_id(&self, rid: &str) -> Result<Option<String>, DomainError> {
        let key = format!("id:{rid}");
        if let Some((stamp, value)) = self
            .branch_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned()
            && stamp.elapsed() < BRANCH_TTL
        {
            return Ok(value);
        }
        let mut out: Option<String> = None;

        let url = format!("{}/repositories/{rid}", self.api_base);
        let cacheable = match self.http.get(url).headers(self.headers()).send().await {
            Ok(response) => {
                let status = response.status();
                if status == StatusCode::OK
                    && let Ok(payload) = response.json::<Value>().await
                    && let Some(full) = payload.get("full_name").and_then(Value::as_str)
                    && full.contains('/')
                {
                    out = Some(full.to_string());
                }
                matches!(status, StatusCode::OK | StatusCode::NOT_FOUND)
            }
            Err(_) => return Ok(None),
        };
        if cacheable {
            cache_put(
                &mut self.branch_cache.lock().unwrap_or_else(|e| e.into_inner()),
                key,
                (Instant::now(), out.clone()),
                CACHE_MAX_ENTRIES,
            );
        }
        Ok(out)
    }

    async fn suggest_repos(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<Suggestion>, DomainError> {
        let q = query.trim();
        if q.chars().count() < 2 {
            return Err(DomainError::BadRequest("Busca muito curta.".into()));
        }
        if q.chars().count() > 200 {
            return Err(DomainError::BadRequest("Busca muito longa.".into()));
        }
        if q.contains('/') {
            let direct = self.suggest_exact(q).await;
            if !direct.is_empty() {
                return Ok(direct);
            }
        }
        let url = format!("{}/search/repositories", self.api_base);
        let response = self
            .http
            .get(url)
            .headers(self.headers())
            .query(&[
                ("q", format!("{q} in:name")),
                ("sort", "stars".to_string()),
                ("order", "desc".to_string()),
                ("per_page", limit.to_string()),
            ])
            .send()
            .await
            .map_err(Self::network_error)?;
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED {
            return Err(DomainError::InvalidToken(
                "Token do GitHub inválido. Verifique em Preferências.".into(),
            ));
        }
        if status == StatusCode::TOO_MANY_REQUESTS {
            return Err(DomainError::rate_limited(
                RATE_LIMIT_MSG,
                retry_after(response.headers(), 60),
            ));
        }
        if status == StatusCode::FORBIDDEN {
            let retry = retry_after(response.headers(), 60);
            let body = Self::response_text_lower(response).await;
            if body.contains("rate limit") {
                return Err(DomainError::rate_limited(RATE_LIMIT_MSG, retry));
            }
            return Err(DomainError::RemoteFailed("HTTP 403".into()));
        }
        if !status.is_success() {
            return Err(DomainError::RemoteFailed(format!("HTTP {status}")));
        }
        let payload: Value = response.json().await.map_err(Self::network_error)?;
        let mut items = Vec::new();
        if let Some(values) = payload.get("items").and_then(Value::as_array) {
            for value in values.iter().take(limit) {
                if value.is_object() {
                    items.push(suggest_item(value));
                }
            }
        }
        Ok(items)
    }

    async fn token_status(&self) -> TokenStatus {
        let now = Instant::now();
        if let Some((stamp, cached)) = self
            .rate_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            && now.duration_since(stamp) < RATE_TTL
        {
            return cached;
        }
        let configured = !self.settings.github_token().is_empty();
        let mut out = TokenStatus {
            configured,
            valid: None,
            remaining: None,
            limit: None,
            rate_limited: false,
        };
        let url = format!("{}/rate_limit", self.api_base);
        let response = match self.http.get(url).headers(self.headers()).send().await {
            Ok(response) => response,
            Err(_) => return out,
        };
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED {
            out.valid = Some(false);
        } else if status == StatusCode::FORBIDDEN {
            out.valid = configured.then_some(false);
            out.rate_limited = true;
        } else if status == StatusCode::OK {
            match response.json::<Value>().await {
                Ok(payload) => {
                    let core = payload.get("resources").and_then(|r| r.get("core"));
                    if let Some(core) = core {
                        out.remaining = core.get("remaining").and_then(Value::as_i64);
                        out.limit = core.get("limit").and_then(Value::as_i64);
                    }
                    out.valid = configured.then_some(true);
                }
                Err(_) => return out,
            }
        }
        *self.rate_cache.lock().unwrap_or_else(|e| e.into_inner()) = Some((now, out.clone()));
        out
    }

    async fn invalidate_remote(&self, owner: &str, repo: &str, branch: &str) {
        let key = format!("{owner}/{repo}@{branch}");
        self.cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
    }

    async fn invalidate_clients(&self) {
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.branch_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        *self.rate_cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::FsSettings;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn settings_for(_server: &MockServer) -> Arc<dyn SettingsStore> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.keep().join(".env");
        std::fs::write(&path, "GITHUB_TOKEN=ghp_testtoken\n").unwrap();
        Arc::new(FsSettings::new(path))
    }

    #[tokio::test]
    async fn fetch_remote_cache_and_sha_archive() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/o/r/commits/main"))
            .and(header("authorization", "Bearer ghp_testtoken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "sha": "abcdef0123456789",
                "commit": {"author": {"date": "2026-01-01T00:00:00Z"}, "message": "msg"}
            })))
            .expect(2)
            .mount(&server)
            .await;
        let settings = settings_for(&server);
        let client = ReqwestGitHubClient::with_api_base(settings, server.uri());
        let out1 = client.fetch_remote("o", "r", "main").await.unwrap();
        assert_eq!(out1.remote_sha, "abcdef0123456789");
        assert!(out1.zipball_url.ends_with("/o/r/zip/abcdef0123456789"));
        let out2 = client.fetch_remote("o", "r", "main").await.unwrap();
        assert_eq!(out2.remote_sha, out1.remote_sha);
        client.invalidate_remote("o", "r", "main").await;
        let _ = client.fetch_remote("o", "r", "main").await;
    }

    #[tokio::test]
    async fn fetch_remote_rate_limit_and_invalid_token() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/o/r/commits/main"))
            .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "120"))
            .mount(&server)
            .await;
        let settings = settings_for(&server);
        let client = ReqwestGitHubClient::with_api_base(settings, server.uri());
        let err = client.fetch_remote("o", "r", "main").await.unwrap_err();
        assert!(matches!(
            err,
            DomainError::RateLimited {
                retry_after: 120,
                ..
            }
        ));

        let server2 = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/o/r/commits/main"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server2)
            .await;
        let settings2 = settings_for(&server2);
        let client2 = ReqwestGitHubClient::with_api_base(settings2, server2.uri());
        let err2 = client2.fetch_remote("o", "r", "main").await.unwrap_err();
        assert!(matches!(err2, DomainError::InvalidToken(_)));
    }

    #[tokio::test]
    async fn suggest_exact_and_search() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/acme/widget"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "full_name": "acme/widget",
                "html_url": "https://github.com/acme/widget",
                "stargazers_count": 42,
                "description": "A widget"
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/search/repositories"))
            .and(query_param("q", "hello in:name"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "items": [{"full_name": "a/hello", "html_url": "https://github.com/a/hello", "stargazers_count": 7, "description": "hi"}]
            })))
            .mount(&server)
            .await;
        let settings = settings_for(&server);
        let client = ReqwestGitHubClient::with_api_base(settings, server.uri());
        let exact = client.suggest_repos("acme/widget", 5).await.unwrap();
        assert_eq!(exact[0].full_name.as_deref(), Some("acme/widget"));
        assert_eq!(exact[0].stars, 42);
        let search = client.suggest_repos("hello", 5).await.unwrap();
        assert_eq!(search[0].full_name.as_deref(), Some("a/hello"));
        assert!(client.suggest_repos("a", 5).await.is_err());
    }

    #[tokio::test]
    async fn token_status_and_cache() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rate_limit"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "resources": {"core": {"remaining": 4999, "limit": 5000}}
            })))
            .expect(1)
            .mount(&server)
            .await;
        let settings = settings_for(&server);
        let client = ReqwestGitHubClient::with_api_base(settings, server.uri());
        let status = client.token_status().await;
        assert!(status.configured);
        assert_eq!(status.valid, Some(true));
        assert_eq!(status.remaining, Some(4999));
        let _ = client.token_status().await;
    }
}
