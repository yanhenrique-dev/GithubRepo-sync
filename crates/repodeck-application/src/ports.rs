use std::path::{Path, PathBuf};

use async_trait::async_trait;
use repodeck_domain::errors::DomainError;
use repodeck_domain::models::{
    Config, Mapping, RemoteCommit, ScannedItem, StateMap, Suggestion, TokenStatus, UpdateStats,
};

#[derive(Debug, Clone, Default)]
pub struct UpdateArtifactResult {
    pub name: String,
    pub backup: Option<String>,
    pub path: String,
    pub old_bytes: Option<u64>,
    pub new_bytes: Option<u64>,
    pub stats: UpdateStats,
}

#[derive(Debug, Clone)]
pub struct RollbackResult {
    pub name: String,
    pub restored_from: String,
    pub path: String,
    pub zip_only: bool,
}

#[async_trait]
pub trait GitHubClient: Send + Sync {
    async fn fetch_remote(
        &self,
        owner: &str,
        repo: &str,
        branch: &str,
    ) -> Result<RemoteCommit, DomainError>;
    async fn repo_default_branch(
        &self,
        owner: &str,
        repo: &str,
    ) -> Result<Option<String>, DomainError>;
    async fn repo_full_name_by_id(&self, rid: &str) -> Result<Option<String>, DomainError>;
    async fn suggest_repos(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<Suggestion>, DomainError>;
    async fn token_status(&self) -> TokenStatus;
    async fn invalidate_remote(&self, owner: &str, repo: &str, branch: &str);
    async fn invalidate_clients(&self);
}

#[async_trait]
pub trait ArtifactUpdater: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    async fn update_one(
        &self,
        base: &Path,
        name: &str,
        owner: &str,
        repo: &str,
        branch: &str,
        zip_url: &str,
        remote_sha: &str,
        token: &str,
        make_backup: bool,
    ) -> Result<UpdateArtifactResult, DomainError>;

    async fn update_zip_only(
        &self,
        base: &Path,
        name: &str,
        zip_url: &str,
        remote_sha: &str,
        token: &str,
        make_backup: bool,
    ) -> Result<UpdateArtifactResult, DomainError>;

    async fn rollback_one(
        &self,
        base: &Path,
        name: &str,
        zip_only: Option<bool>,
    ) -> Result<RollbackResult, DomainError>;

    fn recover_pending(&self, base: &Path, name: Option<&str>, min_age_seconds: f64)
    -> Vec<String>;
}

pub trait StateStore: Send + Sync {
    fn load_mapping(&self, base: &Path) -> Mapping;
    fn save_mapping(&self, base: &Path, mapping: &Mapping) -> Result<(), DomainError>;
    fn load_state(&self, base: &Path) -> StateMap;
    fn save_state(&self, base: &Path, state: &StateMap) -> Result<(), DomainError>;
    fn load_config(&self, base: &Path) -> Config;
    fn save_config(&self, base: &Path, config: &Config) -> Result<(), DomainError>;
    fn can_rollback(&self, base: &Path, state: &StateMap, name: &str, zip_only: bool) -> bool;
    fn update_state(
        &self,
        base: &Path,
        f: &mut dyn FnMut(&mut StateMap),
    ) -> Result<(), DomainError>;
    fn update_mapping(
        &self,
        base: &Path,
        f: &mut dyn FnMut(&mut Mapping),
    ) -> Result<(), DomainError>;
}

pub trait Discovery: Send + Sync {
    fn scan_base(&self, base: &Path) -> Result<Vec<ScannedItem>, DomainError>;
}

pub trait SettingsStore: Send + Sync {
    fn github_token(&self) -> String;
    fn set_github_token(&self, token: &str) -> Result<(), DomainError>;
    fn clear_github_token(&self) -> Result<(), DomainError>;
    fn allow_remote(&self) -> Result<bool, DomainError>;
    fn remote_token(&self) -> String;
    fn host(&self) -> String;
    fn port(&self) -> Result<u16, DomainError>;
    fn log_file(&self) -> Option<PathBuf>;
    fn validate(&self) -> Result<(), DomainError>;
}
