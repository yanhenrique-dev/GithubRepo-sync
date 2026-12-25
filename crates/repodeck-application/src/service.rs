use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{SecondsFormat, Utc};
use futures::future::join_all;
use repodeck_domain::SERVICE_NAME;
use repodeck_domain::errors::DomainError;
use repodeck_domain::models::{
    AuthStatus, CheckResponse, CheckedItem, FlagResponse, HealthResponse, LogResponse,
    MappingEntry, OkResponse, ProgressResponse, RemoteCommit, RollbackResponse, ScanResponse,
    ScannedItem, SuggestResponse, TokenStatus, UpdateResponse, local_sha_for, set_local_sha,
};
use repodeck_domain::validation::{parse_github_url, validate_branch, validate_name};
use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::log::LogBus;
use crate::ports::{
    ArtifactUpdater, Discovery, GitHubClient, RollbackResult, SettingsStore, StateStore,
};
use crate::progress::ProgressBus;

const FORBIDDEN_BASES: &[&str] = &[
    "/", "/bin", "/boot", "/dev", "/etc", "/lib", "/lib64", "/proc", "/root", "/run", "/sbin",
    "/sys", "/usr", "/var",
];

pub struct AppService {
    pub state: Arc<dyn StateStore>,
    pub discovery: Arc<dyn Discovery>,
    pub github: Arc<dyn GitHubClient>,
    pub updater: Arc<dyn ArtifactUpdater>,
    pub settings: Arc<dyn SettingsStore>,
    pub progress: Arc<ProgressBus>,
    pub log: Arc<LogBus>,
    pub version: String,
    pub check_timeout: Duration,
    pub max_check_items: usize,
    pub update_remote_timeout: Duration,
}

impl AppService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        state: Arc<dyn StateStore>,
        discovery: Arc<dyn Discovery>,
        github: Arc<dyn GitHubClient>,
        updater: Arc<dyn ArtifactUpdater>,
        settings: Arc<dyn SettingsStore>,
        progress: Arc<ProgressBus>,
        log: Arc<LogBus>,
        version: impl Into<String>,
    ) -> Self {
        Self {
            state,
            discovery,
            github,
            updater,
            settings,
            progress,
            log,
            version: version.into(),
            check_timeout: Duration::from_secs(60),
            max_check_items: 1000,
            update_remote_timeout: Duration::from_secs(30),
        }
    }

    pub fn is_forbidden_base(base: &Path) -> bool {
        let Ok(resolved) = std::fs::canonicalize(base) else {
            return true;
        };
        let resolved_str = resolved.to_string_lossy();
        FORBIDDEN_BASES.iter().any(|item| {
            if *item == "/" {
                resolved_str == "/"
            } else {
                resolved_str == *item || resolved_str.starts_with(&format!("{item}/"))
            }
        })
    }

    /// Mesmo resolve_base da v1: expande ~, exige diretório existente e bloqueia
    /// subárvores de sistema.
    pub fn resolve_base(&self, path: &str) -> Result<PathBuf, DomainError> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err(DomainError::BadRequest(
                "Informe o caminho da pasta.".into(),
            ));
        }
        let expanded = if let Some(rest) = trimmed.strip_prefix("~/") {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default();
            home.join(rest)
        } else if trimmed == "~" {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
        } else {
            PathBuf::from(trimmed)
        };
        let base = std::fs::canonicalize(&expanded)
            .map_err(|_| DomainError::BadRequest(format!("Caminho inválido: {path:?}")))?;
        if !base.is_dir() {
            return Err(DomainError::BadRequest(format!(
                "Pasta não existe: {}",
                base.display()
            )));
        }
        if Self::is_forbidden_base(&base) {
            return Err(DomainError::BadRequest(
                "Pasta de sistema não permitida.".into(),
            ));
        }
        Ok(base)
    }

    fn artifact_exists(item: &ScannedItem, zip_only: bool) -> bool {
        let raw = if zip_only {
            item.zip_path.as_deref()
        } else {
            item.local_dir.as_deref()
        };
        let Some(raw) = raw.filter(|s| !s.is_empty()) else {
            return false;
        };
        let path = Path::new(raw);
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return false;
        };
        if meta.file_type().is_symlink() {
            return false;
        }
        if zip_only {
            meta.is_file()
        } else {
            meta.is_dir()
        }
    }

    fn state_lock_guard(base: &Path) -> std::sync::MutexGuard<'static, ()> {
        // Lock global simples para serializar load/save de estado entre tasks.
        // O lock por base fica no updater; este evita corrida em check/rename.
        static STATE_GUARD: Mutex<()> = Mutex::new(());
        let _ = base;
        STATE_GUARD.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn auth_status(&self, authenticated: bool) -> Result<AuthStatus, DomainError> {
        let remote = self.settings.allow_remote()?;
        Ok(AuthStatus {
            remote,
            authenticated: if remote { authenticated } else { true },
        })
    }

    pub fn health(&self) -> HealthResponse {
        HealthResponse {
            ok: true,
            service: SERVICE_NAME.to_string(),
            version: self.version.clone(),
        }
    }

    pub fn log_lines(&self) -> LogResponse {
        LogResponse {
            lines: self.log.lines(),
        }
    }

    pub fn progress_current(&self) -> ProgressResponse {
        self.progress.current()
    }

    pub async fn scan(&self, path: &str) -> Result<ScanResponse, DomainError> {
        let base = self.resolve_base(path)?;
        if let Ok(recovered) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.updater.recover_pending(&base, None, 30.0)
        })) && !recovered.is_empty()
        {
            self.log.push(format!(
                "JOURNAL recuperado no scan: {}",
                recovered.join(", ")
            ));
        }
        let items = self
            .discovery
            .scan_base(&base)
            .map_err(|err| DomainError::ScanInvalid(err.to_string()))?;
        let _guard = Self::state_lock_guard(&base);
        let cfg = self.state.load_config(&base);
        let state = self.state.load_state(&base);
        drop(_guard);
        let mut out = Vec::with_capacity(items.len());
        for mut item in items {
            let selected_exists = Self::artifact_exists(&item, cfg.zip_only);
            let other_exists = Self::artifact_exists(&item, !cfg.zip_only);
            item.local_sha = local_sha_for(
                &state,
                &item.name,
                cfg.zip_only,
                other_exists,
                selected_exists,
            );
            item.can_rollback = self
                .state
                .can_rollback(&base, &state, &item.name, cfg.zip_only);
            item.last_check = state
                .get(&item.name)
                .and_then(|entry| entry.get("last_check"))
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            out.push(item);
        }
        self.log
            .push(format!("SCAN {} -> {} itens.", base.display(), out.len()));
        Ok(ScanResponse {
            path: base.to_string_lossy().to_string(),
            items: out,
            zip_only: cfg.zip_only,
            backup: cfg.backup,
        })
    }

    async fn resolve_with_fallback(
        &self,
        item: &ScannedItem,
        timeout_secs: Duration,
    ) -> Result<(RemoteCommit, String), DomainError> {
        let owner = item.owner.clone().unwrap_or_default();
        let repo = item.repo.clone().unwrap_or_default();
        let branch = item.branch.clone();
        let operation = async {
            match self.github.fetch_remote(&owner, &repo, &branch).await {
                Ok(remote) => Ok((remote, branch.clone())),
                Err(err)
                    if !item.branch_explicit
                        && matches!(
                            err,
                            DomainError::RemoteBranchMissing(_) | DomainError::BadRequest(_)
                        ) =>
                {
                    let resolved = self.github.repo_default_branch(&owner, &repo).await?;
                    let Some(resolved) = resolved.filter(|r| r != &branch) else {
                        return Err(err);
                    };
                    let remote = self.github.fetch_remote(&owner, &repo, &resolved).await?;
                    Ok((remote, resolved))
                }
                Err(err) => Err(err),
            }
        };
        timeout(timeout_secs, operation)
            .await
            .map_err(|_| DomainError::RemoteTimeout("Tempo esgotado consultando GitHub.".into()))?
    }

    fn persist_branch(&self, base: &Path, item: &ScannedItem, branch: &str) {
        if item.branch_explicit || branch == item.branch {
            return;
        }
        let outcome = self.state.update_mapping(base, &mut |mapping| {
            let Some(current) = mapping.get_mut(&item.name) else {
                return;
            };
            if let Some(url) = &item.github_url
                && &current.url != url
            {
                return;
            }
            if current.branch_explicit == Some(true) {
                return;
            }
            if let Some(current_branch) = &current.branch
                && !current_branch.is_empty()
                && current_branch != &item.branch
            {
                return;
            }
            current.branch = Some(branch.to_string());
            current.branch_explicit = Some(false);
        });
        if let Err(err) = outcome {
            self.log
                .push(format!("BRANCH {} não persistida: {}", item.name, err));
        }
    }

    async fn check_one(
        &self,
        base: &Path,
        item: &ScannedItem,
        zip_only: bool,
        sem: &Semaphore,
    ) -> CheckedItem {
        let _permit = sem.acquire().await;
        let started = Instant::now();
        let result: Result<CheckedItem, DomainError> = async {
            let (remote, resolved_branch) = self
                .resolve_with_fallback(item, self.check_timeout)
                .await
                .map_err(|err| match err {
                    DomainError::RemoteTimeout(_) => DomainError::RemoteTimeout(format!(
                        "Tempo esgotado ({:.0}s) consultando GitHub",
                        self.check_timeout.as_secs_f64()
                    )),
                    other => other,
                })?;
            self.persist_branch(base, item, &resolved_branch);

            let (state, cfg) = {
                let _guard = Self::state_lock_guard(base);
                (self.state.load_state(base), self.state.load_config(base))
            };
            let _ = cfg;
            let mode = zip_only;
            let selected_exists = Self::artifact_exists(item, mode);
            let other_exists = Self::artifact_exists(item, !mode);
            let local_sha = local_sha_for(&state, &item.name, mode, other_exists, selected_exists);
            if started.elapsed().as_secs_f64() > 10.0 {
                self.log.push(format!(
                    "CHECK lento: {} levou {:.1}s.",
                    item.name,
                    started.elapsed().as_secs_f64()
                ));
            }
            let mut checked = CheckedItem::from_scanned(item.clone());
            checked.item.branch = resolved_branch;
            checked.item.local_sha = local_sha.clone();
            checked.item.can_rollback = self.state.can_rollback(base, &state, &item.name, mode);
            checked.behind =
                selected_exists.then(|| local_sha.as_deref() != Some(&remote.remote_sha));
            checked.remote_sha = Some(remote.remote_sha.clone());
            checked.remote_date = remote.remote_date.clone();
            checked.remote_message = Some(remote.remote_message.clone());
            checked.release_tag = remote.release_tag.clone();
            checked.source = Some(remote.source.clone());
            checked.zipball_url = Some(remote.zipball_url.clone());
            checked.canonical_url = remote.canonical_url.clone();

            if let Some(canon) = remote.canonical_url.as_deref()
                && item.github_url.as_deref() != Some(canon)
            {
                let old_url = item.github_url.clone().unwrap_or_default();
                let result = self.state.update_mapping(base, &mut |mapping| {
                    if let Some(current) = mapping.get_mut(&item.name)
                        && current.url == old_url
                    {
                        current.url = canon.to_string();
                    }
                });
                if let Err(err) = result {
                    self.log
                        .push(format!("RENAME {} não persistido: {}", item.name, err));
                }
                checked.item.github_url = Some(canon.to_string());
                if let Some((owner, repo)) = parse_github_url(canon) {
                    checked.item.owner = Some(owner);
                    checked.item.repo = Some(repo);
                }
                self.log.push(format!(
                    "RENAME {}: {} -> {}",
                    item.name,
                    item.github_url.as_deref().unwrap_or("?"),
                    canon
                ));
            }
            Ok(checked)
        }
        .await;
        match result {
            Ok(checked) => checked,
            Err(DomainError::RemoteTimeout(message)) => {
                CheckedItem::from_scanned(item.clone()).with_error(message)
            }
            Err(err) => CheckedItem::from_scanned(item.clone()).with_error(err.to_string()),
        }
    }

    pub async fn check(&self, path: &str) -> Result<CheckResponse, DomainError> {
        let base = self.resolve_base(path)?;
        let items: Vec<ScannedItem> = self
            .discovery
            .scan_base(&base)
            .map_err(|err| DomainError::ScanInvalid(err.to_string()))?
            .into_iter()
            .filter(|item| item.mapped)
            .collect();
        if items.len() > self.max_check_items {
            return Err(DomainError::CheckLimitExceeded(format!(
                "Limite de {} repos por check excedido.",
                self.max_check_items
            )));
        }
        if items.is_empty() {
            return Ok(CheckResponse {
                path: base.to_string_lossy().to_string(),
                items: Vec::new(),
            });
        }
        let zip_only = {
            let _guard = Self::state_lock_guard(&base);
            self.state.load_config(&base).zip_only
        };
        let sem = Semaphore::new(5);
        let futures: Vec<_> = items
            .iter()
            .map(|item| self.check_one(&base, item, zip_only, &sem))
            .collect();
        let out = join_all(futures).await;
        let checked_at = Utc::now().to_rfc3339_opts(SecondsFormat::AutoSi, true);
        {
            let mut changed = false;
            let result = self.state.update_state(&base, &mut |latest_state| {
                for item in &out {
                    if item.error.is_some() {
                        continue;
                    }
                    let entry = latest_state.entry(item.item.name.clone()).or_default();
                    entry.insert(
                        "last_check".to_string(),
                        serde_json::Value::String(checked_at.clone()),
                    );
                    changed = true;
                }
            });
            if changed && let Err(err) = result {
                self.log.push(format!("CHECK estado não persistido: {err}"));
            }
        }
        self.log
            .push(format!("CHECK {} -> {} repos.", base.display(), out.len()));
        Ok(CheckResponse {
            path: base.to_string_lossy().to_string(),
            items: out,
        })
    }

    pub async fn update_artifact(
        &self,
        path: &str,
        name: &str,
    ) -> Result<UpdateResponse, DomainError> {
        let base = self.resolve_base(path)?;
        validate_name(name)?;
        let items: HashMap<String, ScannedItem> = self
            .discovery
            .scan_base(&base)
            .map_err(|err| DomainError::ScanInvalid(err.to_string()))?
            .into_iter()
            .map(|item| (item.name.clone(), item))
            .collect();
        let Some(item) = items.get(name).filter(|item| item.mapped) else {
            return Err(DomainError::UnmappedRepo(format!(
                "{name} não mapeado para GitHub."
            )));
        };
        let (remote, branch) = match self
            .resolve_with_fallback(item, self.update_remote_timeout)
            .await
        {
            Ok(value) => value,
            Err(DomainError::RemoteTimeout(_)) => {
                return Err(DomainError::RemoteTimeout(
                    "Tempo esgotado consultando GitHub.".into(),
                ));
            }
            Err(err @ (DomainError::InvalidToken(_) | DomainError::RateLimited { .. })) => {
                return Err(err);
            }
            Err(DomainError::RemoteBranchMissing(_) | DomainError::BadRequest(_)) => {
                return Err(DomainError::RemoteBranchMissing(format!(
                    "Falha ao consultar GitHub: branch {} não existe.",
                    item.branch
                )));
            }
            Err(err) => {
                return Err(DomainError::RemoteFailed(format!(
                    "Falha ao consultar GitHub: {err}"
                )));
            }
        };
        self.persist_branch(&base, item, &branch);
        let cfg = {
            let _guard = Self::state_lock_guard(&base);
            self.state.load_config(&base)
        };
        let token = self.settings.github_token();
        let owner = item.owner.clone().unwrap_or_default();
        let repo = item.repo.clone().unwrap_or_default();
        let result = if cfg.zip_only {
            self.updater
                .update_zip_only(
                    &base,
                    name,
                    &remote.zipball_url,
                    &remote.remote_sha,
                    &token,
                    cfg.backup,
                )
                .await
        } else {
            self.updater
                .update_one(
                    &base,
                    name,
                    &owner,
                    &repo,
                    &branch,
                    &remote.zipball_url,
                    &remote.remote_sha,
                    &token,
                    cfg.backup,
                )
                .await
        };
        let artifact = match result {
            Ok(artifact) => artifact,
            Err(err) => {
                self.progress.clear(name);
                return Err(DomainError::UpdateFailed(format!(
                    "Falha ao atualizar: {err}"
                )));
            }
        };
        let speed_bps = artifact.stats.speed_bps();
        self.progress.clear(name);
        self.github.invalidate_remote(&owner, &repo, &branch).await;
        {
            let result = self.state.update_state(&base, &mut |state| {
                let current = local_sha_for(state, name, cfg.zip_only, false, true);
                if current.as_deref() != Some(remote.remote_sha.as_str()) {
                    set_local_sha(state, name, &remote.remote_sha, cfg.zip_only);
                }
            });
            if let Err(err) = result {
                self.log.push(format!("UPDATE state save falhou: {err}"));
            }
        }
        self.log.push(format!(
            "UPDATE {name} OK backup={} dl={}B {}B/s old={}B new={}B",
            artifact.backup.as_deref().unwrap_or("None"),
            artifact.stats.download_bytes.unwrap_or(0),
            speed_bps.unwrap_or(0.0),
            artifact.old_bytes.unwrap_or(0),
            artifact.new_bytes.unwrap_or(0),
        ));
        Ok(UpdateResponse {
            ok: true,
            name: name.to_string(),
            remote_sha: remote.remote_sha,
            zip_only: cfg.zip_only,
            path: artifact.path,
            backup: artifact.backup,
            old_bytes: artifact.old_bytes,
            new_bytes: artifact.new_bytes,
            download_bytes: artifact.stats.download_bytes,
            speed_bps,
        })
    }

    pub async fn rollback(&self, path: &str, name: &str) -> Result<RollbackResponse, DomainError> {
        let base = self.resolve_base(path)?;
        validate_name(name)?;
        let cfg = {
            let _guard = Self::state_lock_guard(&base);
            self.state.load_config(&base)
        };
        let result: RollbackResult = self
            .updater
            .rollback_one(&base, name, Some(cfg.zip_only))
            .await
            .map_err(|err| match err {
                DomainError::BadRequest(_) => err,
                DomainError::Io(message) => DomainError::BadRequest(message),
                other => DomainError::BadRequest(other.to_string()),
            })?;
        self.log
            .push(format!("ROLLBACK {name} <- {}", result.restored_from));
        Ok(RollbackResponse {
            ok: true,
            name: result.name,
            restored_from: result.restored_from,
            path: result.path,
            zip_only: result.zip_only,
        })
    }

    pub async fn map(
        &self,
        path: &str,
        name: &str,
        url: &str,
        branch: Option<&str>,
    ) -> Result<OkResponse, DomainError> {
        let base = self.resolve_base(path)?;
        validate_name(name)?;
        if parse_github_url(url).is_none() {
            return Err(DomainError::BadRequest("URL de GitHub inválida.".into()));
        }
        let branch = branch.map(str::trim).filter(|b| !b.is_empty());
        if let Some(branch) = branch {
            validate_branch(branch)?;
        }
        self.state.update_mapping(&base, &mut |mapping| {
            let entry = MappingEntry {
                url: url.trim().to_string(),
                branch: branch.map(ToString::to_string),
                branch_explicit: branch.map(|_| true),
            };
            mapping.insert(name.to_string(), entry);
        })?;
        self.log.push(format!("MAP {name} -> {}", url.trim()));
        Ok(OkResponse { ok: true })
    }

    fn set_config_flag(
        &self,
        path: &str,
        key: &str,
        value: bool,
        label: &str,
    ) -> Result<FlagResponse, DomainError> {
        let base = self.resolve_base(path)?;
        {
            let _guard = Self::state_lock_guard(&base);
            let mut cfg = self.state.load_config(&base);
            match key {
                "zip_only" => cfg.zip_only = value,
                "backup" => cfg.backup = value,
                _ => {}
            }
            self.state.save_config(&base, &cfg)?;
        }
        self.log
            .push(format!("{label} {} -> {value}", base.display()));
        Ok(FlagResponse {
            ok: true,
            zip_only: (key == "zip_only").then_some(value),
            backup: (key == "backup").then_some(value),
        })
    }

    pub fn set_mode(&self, path: &str, zip_only: bool) -> Result<FlagResponse, DomainError> {
        self.set_config_flag(path, "zip_only", zip_only, "MODE")
    }

    pub fn set_backup(&self, path: &str, backup: bool) -> Result<FlagResponse, DomainError> {
        self.set_config_flag(path, "backup", backup, "BACKUP")
    }

    pub async fn suggest(&self, query: &str) -> Result<SuggestResponse, DomainError> {
        let items = self.github.suggest_repos(query, 5).await?;
        Ok(SuggestResponse { items })
    }

    pub async fn token_status(&self) -> TokenStatus {
        self.github.token_status().await
    }

    pub async fn set_token(&self, token: &str) -> Result<OkResponse, DomainError> {
        self.settings.set_github_token(token)?;
        self.github.invalidate_clients().await;
        self.log.push("TOKEN salvo localmente em .env.");
        Ok(OkResponse { ok: true })
    }

    pub async fn delete_token(&self) -> Result<OkResponse, DomainError> {
        self.settings.clear_github_token()?;
        self.github.invalidate_clients().await;
        self.log.push("TOKEN removido do .env local.");
        Ok(OkResponse { ok: true })
    }
}
