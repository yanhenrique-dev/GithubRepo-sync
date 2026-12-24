use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// Mapping persistido em `repos.json`. Aceita string legada ou objeto.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MappingEntry {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch_explicit: Option<bool>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum MappingEntryRepr {
    Legacy(String),
    Object {
        url: String,
        branch: Option<String>,
        branch_explicit: Option<bool>,
    },
}

impl<'de> Deserialize<'de> for MappingEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = MappingEntryRepr::deserialize(deserializer)?;
        Ok(match repr {
            MappingEntryRepr::Legacy(url) => MappingEntry {
                url: url.trim().to_string(),
                branch: None,
                branch_explicit: None,
            },
            MappingEntryRepr::Object {
                url,
                branch,
                branch_explicit,
            } => MappingEntry {
                url: url.trim().to_string(),
                branch: branch.and_then(|b| {
                    let trimmed = b.trim().to_string();
                    (!trimmed.is_empty()).then_some(trimmed)
                }),
                branch_explicit,
            },
        })
    }
}

pub type Mapping = BTreeMap<String, MappingEntry>;

/// Estado por repo em `.ghreposync/state.json`. Mantemos campos arbitrários
/// como Value para preservar o formato da v1 (backup_path, updated_at, etc.).
pub type StateEntry = Map<String, Value>;
pub type StateMap = BTreeMap<String, StateEntry>;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    #[serde(default)]
    pub zip_only: bool,
    #[serde(default = "default_true")]
    pub backup: bool,
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            zip_only: false,
            backup: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct AuthStatus {
    pub remote: bool,
    pub authenticated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScannedItem {
    pub name: String,
    pub mapped: bool,
    pub auto: bool,
    pub branch: String,
    pub branch_explicit: bool,
    #[serde(default)]
    pub local_dir: Option<String>,
    #[serde(default)]
    pub zip_path: Option<String>,
    #[serde(default)]
    pub github_url: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub suggested_repo: Option<String>,
    #[serde(default)]
    pub tried: Option<Vec<String>>,
    #[serde(default)]
    pub local_sha: Option<String>,
    #[serde(default)]
    pub can_rollback: bool,
    #[serde(default)]
    pub last_check: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CheckedItem {
    #[serde(flatten)]
    pub item: ScannedItem,
    #[serde(default)]
    pub behind: Option<bool>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub remote_sha: Option<String>,
    #[serde(default)]
    pub remote_date: Option<String>,
    #[serde(default)]
    pub remote_message: Option<String>,
    #[serde(default)]
    pub release_tag: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub zipball_url: Option<String>,
    #[serde(default)]
    pub canonical_url: Option<String>,
}

impl CheckedItem {
    pub fn from_scanned(item: ScannedItem) -> Self {
        Self {
            item,
            ..Self::default()
        }
    }

    pub fn with_error(mut self, message: impl Into<String>) -> Self {
        self.error = Some(message.into());
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RemoteCommit {
    pub remote_sha: String,
    #[serde(default)]
    pub remote_date: Option<String>,
    #[serde(default)]
    pub remote_message: String,
    #[serde(default)]
    pub release_tag: Option<String>,
    #[serde(default)]
    pub source: String,
    pub zipball_url: String,
    #[serde(default)]
    pub canonical_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResponse {
    pub path: String,
    pub items: Vec<ScannedItem>,
    pub zip_only: bool,
    pub backup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckResponse {
    pub path: String,
    pub items: Vec<CheckedItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateResponse {
    pub ok: bool,
    pub name: String,
    pub remote_sha: String,
    pub zip_only: bool,
    pub path: String,
    #[serde(default)]
    pub backup: Option<String>,
    #[serde(default)]
    pub old_bytes: Option<u64>,
    #[serde(default)]
    pub new_bytes: Option<u64>,
    #[serde(default)]
    pub download_bytes: Option<u64>,
    #[serde(default)]
    pub speed_bps: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RollbackResponse {
    pub ok: bool,
    pub name: String,
    pub restored_from: String,
    pub path: String,
    pub zip_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TokenStatus {
    pub configured: bool,
    #[serde(default)]
    pub valid: Option<bool>,
    #[serde(default)]
    pub remaining: Option<i64>,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub rate_limited: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Suggestion {
    #[serde(default)]
    pub full_name: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub stars: i64,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SuggestResponse {
    pub items: Vec<Suggestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LogResponse {
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HealthResponse {
    pub ok: bool,
    pub service: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OkResponse {
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FlagResponse {
    pub ok: bool,
    #[serde(default)]
    pub zip_only: Option<bool>,
    #[serde(default)]
    pub backup: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProgressResponse {
    pub active: bool,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub downloaded: u64,
    #[serde(default)]
    pub total: Option<u64>,
    #[serde(default)]
    pub percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateStats {
    #[serde(default)]
    pub remote_sha: Option<String>,
    #[serde(default)]
    pub download_bytes: Option<u64>,
    #[serde(default)]
    pub download_secs: Option<f64>,
}

impl UpdateStats {
    pub fn speed_bps(&self) -> Option<f64> {
        let bytes = self.download_bytes.unwrap_or(0) as f64;
        let secs = self.download_secs.unwrap_or(0.0);
        if bytes > 0.0 && secs > 0.0 {
            Some((bytes / secs * 10.0).round() / 10.0)
        } else {
            None
        }
    }
}

// ---- helpers de state (equivalentes a core/state.py) ----

pub fn local_sha_for(
    state: &StateMap,
    name: &str,
    zip_only: bool,
    other_artifact_exists: bool,
    artifact_exists: bool,
) -> Option<String> {
    let entry = state.get(name)?;
    if !artifact_exists {
        return None;
    }
    let key = if zip_only { "zip_sha" } else { "dir_sha" };
    let other = if zip_only { "dir_sha" } else { "zip_sha" };
    if let Some(value) = entry
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Some(value.to_string());
    }
    if entry
        .get(other)
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty())
    {
        return None;
    }
    if other_artifact_exists {
        return None;
    }
    entry
        .get("local_sha")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

pub fn set_local_sha<'a>(
    state: &'a mut StateMap,
    name: &str,
    sha: &str,
    zip_only: bool,
) -> &'a mut StateEntry {
    let entry = state.entry(name.to_string()).or_default();
    entry.insert(
        if zip_only { "zip_sha" } else { "dir_sha" }.to_string(),
        Value::String(sha.to_string()),
    );
    entry.insert("local_sha".to_string(), Value::String(sha.to_string()));
    entry
}

pub fn clear_local_sha<'a>(
    state: &'a mut StateMap,
    name: &str,
    zip_only: bool,
) -> &'a mut StateEntry {
    let entry = state.entry(name.to_string()).or_default();
    entry.remove(if zip_only { "zip_sha" } else { "dir_sha" });
    entry.remove("local_sha");
    entry
}

pub fn can_rollback(state: &StateMap, base: &std::path::Path, name: &str, zip_only: bool) -> bool {
    let Some(entry) = state.get(name) else {
        return false;
    };
    let keys: [&str; 2] = if zip_only {
        ["zip_backup_path", "backup_path"]
    } else {
        ["dir_backup_path", "backup_path"]
    };
    for key in keys {
        let Some(raw) = entry
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let path = std::path::Path::new(raw);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            base.join(path)
        };
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_symlink() && path.exists() {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mapping_accepts_legacy_string_and_object() {
        let mapping: Mapping = serde_json::from_str(
            r#"{"a":"https://github.com/o/r","b":{"url":"https://github.com/o/r2","branch":"dev","branch_explicit":true}}"#,
        )
        .unwrap();
        assert_eq!(mapping["a"].url, "https://github.com/o/r");
        assert_eq!(mapping["a"].branch, None);
        assert_eq!(mapping["b"].branch.as_deref(), Some("dev"));
        assert_eq!(mapping["b"].branch_explicit, Some(true));
    }

    #[test]
    fn state_shas_are_independent_and_legacy_fallback() {
        let mut state = StateMap::new();
        set_local_sha(&mut state, "repo", "dir-sha", false);
        set_local_sha(&mut state, "repo", "zip-sha", true);
        assert_eq!(
            local_sha_for(&state, "repo", false, false, true).as_deref(),
            Some("dir-sha")
        );
        assert_eq!(
            local_sha_for(&state, "repo", true, false, true).as_deref(),
            Some("zip-sha")
        );
        assert_eq!(local_sha_for(&state, "repo", false, true, false), None);
        clear_local_sha(&mut state, "repo", false);
        assert_eq!(state["repo"].get("dir_sha"), None);
        assert_eq!(state["repo"].get("zip_sha"), Some(&json!("zip-sha")));
    }

    #[test]
    fn config_defaults() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert!(!cfg.zip_only && cfg.backup);
        // tipos errados não viram true
        assert!(serde_json::from_str::<Config>(r#"{"zip_only":"false"}"#).is_err());
    }
}
