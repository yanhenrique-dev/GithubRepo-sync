use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use repodeck_application::ports::StateStore;
use repodeck_domain::errors::DomainError;
use repodeck_domain::models::{
    Config, Mapping, MappingEntry, StateMap, can_rollback as domain_can_rollback,
};
use serde_json::{Map, Value};

pub const STATE_DIR_NAME: &str = ".ghreposync";
pub const LEGACY_STATE_DIR_NAME: &str = ".alldown";
pub const MAX_JSON_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Default)]
pub struct FsStateStore {
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl FsStateStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock_for(&self, base: &Path) -> Arc<Mutex<()>> {
        let key = fs::canonicalize(base)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| base.to_string_lossy().to_string());
        let mut locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        if locks.len() >= 256 && !locks.contains_key(&key) {
            let dead: Vec<String> = locks
                .iter()
                .filter(|(_, lock)| Arc::strong_count(lock) == 1)
                .map(|(k, _)| k.clone())
                .collect();
            for k in dead {
                locks.remove(&k);
            }
        }
        locks
            .entry(key)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    pub fn state_dir(base: &Path) -> PathBuf {
        let current = base.join(STATE_DIR_NAME);
        let legacy = base.join(LEGACY_STATE_DIR_NAME);
        let current_meta = fs::symlink_metadata(&current);
        let legacy_meta = fs::symlink_metadata(&legacy);
        let current_exists = current_meta.is_ok();
        let legacy_is_dir = legacy_meta
            .as_ref()
            .is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink());
        if !current_exists && legacy_is_dir {
            match fs::rename(&legacy, &current) {
                Ok(()) => current,
                Err(_) => legacy, // base somente-leitura: continua lendo o legado
            }
        } else {
            current
        }
    }

    fn state_file(base: &Path) -> PathBuf {
        Self::state_dir(base).join("state.json")
    }

    fn config_file(base: &Path) -> PathBuf {
        Self::state_dir(base).join("config.json")
    }
}

fn fsync_dir(parent: &Path) {
    if let Ok(dir) = OpenOptions::new().read(true).open(parent) {
        let _ = dir.sync_all();
    }
}

fn quarantine_file(fp: &Path) -> Option<PathBuf> {
    let stamp = Utc::now().format("%Y%m%d-%H%M%S-%6f");
    let name = fp.file_name()?.to_string_lossy();
    for attempt in 0..100 {
        let suffix = if attempt == 0 {
            String::new()
        } else {
            format!("-{attempt}")
        };
        let dest = fp.with_file_name(format!("{name}.corrupt-{stamp}{suffix}"));
        if fs::symlink_metadata(&dest).is_err() {
            if fs::rename(fp, &dest).is_ok() {
                return Some(dest);
            }
            return None;
        }
    }
    None
}

fn read_backup_text(fp: &Path) -> Option<String> {
    let bak = fp.with_file_name(format!("{}.bak", fp.file_name()?.to_string_lossy()));
    let meta = fs::symlink_metadata(&bak).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_JSON_BYTES {
        return None;
    }
    let text = fs::read_to_string(&bak).ok()?;
    serde_json::from_str::<Value>(&text).ok()?;
    Some(text)
}

fn restore_backup(fp: &Path, default: Value) -> Value {
    let Some(text) = read_backup_text(fp) else {
        return default;
    };
    let _ = atomic_write_text(fp, &text, false);
    serde_json::from_str(&text).unwrap_or(default)
}

fn atomic_write_text(fp: &Path, text: &str, backup: bool) -> Result<(), DomainError> {
    let meta = fs::symlink_metadata(fp).ok();
    if meta.as_ref().is_some_and(|m| m.file_type().is_symlink()) {
        return Err(DomainError::BadRequest(format!(
            "arquivo não pode ser symlink: {}",
            fp.display()
        )));
    }
    let parent = fp.parent().unwrap_or_else(|| Path::new("."));
    let parent_meta = fs::symlink_metadata(parent).ok();
    if parent_meta
        .as_ref()
        .is_some_and(|m| m.file_type().is_symlink())
    {
        return Err(DomainError::BadRequest(format!(
            "diretório de estado não pode ser symlink: {}",
            parent.display()
        )));
    }
    if parent_meta.as_ref().is_some_and(|m| !m.is_dir()) {
        return Err(DomainError::BadRequest(format!(
            "estado não é diretório: {}",
            parent.display()
        )));
    }
    fs::create_dir_all(parent).map_err(|e| DomainError::Io(e.to_string()))?;
    let name = fp.file_name().unwrap_or_default().to_string_lossy();
    let mut tmp = tempfile::Builder::new()
        .prefix(&format!("{name}."))
        .suffix(".tmp")
        .tempfile_in(parent)
        .map_err(|e| DomainError::Io(e.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = tmp
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o600));
    }
    tmp.write_all(text.as_bytes())
        .map_err(|e| DomainError::Io(e.to_string()))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| DomainError::Io(e.to_string()))?;
    tmp.persist(fp)
        .map_err(|e| DomainError::Io(e.error.to_string()))?;
    fsync_dir(parent);
    if backup {
        let bak = fp.with_file_name(format!("{name}.bak"));
        let _ = atomic_write_text(&bak, text, false);
    }
    Ok(())
}

fn read_json(fp: &Path, default: Value) -> Value {
    if let Some(parent) = fp.parent()
        && fs::symlink_metadata(parent)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false)
    {
        return default;
    }
    let meta = fs::symlink_metadata(fp);
    if let Ok(meta) = &meta
        && meta.file_type().is_symlink()
    {
        return default;
    }
    if meta.is_err() {
        return restore_backup(fp, default);
    }
    let result = (|| -> Result<Value, String> {
        let meta = fs::metadata(fp).map_err(|e| e.to_string())?;
        if meta.len() > MAX_JSON_BYTES {
            return Err("arquivo de estado excede o tamanho máximo".to_string());
        }
        let text = fs::read_to_string(fp).map_err(|e| e.to_string())?;
        serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())
    })();
    match result {
        Ok(value) => value,
        Err(_) => {
            quarantine_file(fp);
            restore_backup(fp, default)
        }
    }
}

fn json_text(value: &Value) -> Result<String, DomainError> {
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(value).map_err(|e| DomainError::Internal(e.to_string()))?
    );
    if text.len() as u64 > MAX_JSON_BYTES {
        return Err(DomainError::BadRequest(format!(
            "estado excede {MAX_JSON_BYTES} bytes"
        )));
    }
    Ok(text)
}

fn parse_mapping(value: Value) -> Mapping {
    let Some(obj) = value.as_object() else {
        return Mapping::new();
    };
    let mut out = Mapping::new();
    for (name, raw) in obj {
        let (url, branch, explicit) = match raw {
            Value::String(s) => (s.trim().to_string(), None, None),
            Value::Object(entry) => {
                let Some(url) = entry.get("url").and_then(Value::as_str) else {
                    continue;
                };
                let branch = entry
                    .get("branch")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);
                let explicit = entry.get("branch_explicit").and_then(Value::as_bool);
                (url.trim().to_string(), branch, explicit)
            }
            _ => continue,
        };
        if url.is_empty() {
            continue;
        }
        out.insert(
            name.clone(),
            MappingEntry {
                url,
                branch,
                branch_explicit: explicit,
            },
        );
    }
    out
}

fn parse_state(value: Value) -> StateMap {
    let Some(obj) = value.as_object() else {
        return StateMap::new();
    };
    let mut out = StateMap::new();
    for (name, raw) in obj {
        if let Value::Object(entry) = raw {
            out.insert(name.clone(), entry.clone());
        }
    }
    out
}

fn parse_config(value: &Value) -> Config {
    let Some(obj) = value.as_object() else {
        return Config::default();
    };
    Config {
        zip_only: obj
            .get("zip_only")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        backup: obj.get("backup").and_then(Value::as_bool).unwrap_or(true),
    }
}

impl StateStore for FsStateStore {
    fn load_mapping(&self, base: &Path) -> Mapping {
        parse_mapping(read_json(
            &base.join("repos.json"),
            Value::Object(Map::new()),
        ))
    }

    fn save_mapping(&self, base: &Path, mapping: &Mapping) -> Result<(), DomainError> {
        let guard = self.lock_for(base);
        let _lock = guard.lock().unwrap_or_else(|e| e.into_inner());
        let _file_lock = crate::locks::acquire(base, "state")?;
        let value =
            serde_json::to_value(mapping).map_err(|e| DomainError::Internal(e.to_string()))?;
        atomic_write_text(&base.join("repos.json"), &json_text(&value)?, true)
    }

    fn load_state(&self, base: &Path) -> StateMap {
        parse_state(read_json(
            &Self::state_file(base),
            Value::Object(Map::new()),
        ))
    }

    fn save_state(&self, base: &Path, state: &StateMap) -> Result<(), DomainError> {
        let guard = self.lock_for(base);
        let _lock = guard.lock().unwrap_or_else(|e| e.into_inner());
        let _file_lock = crate::locks::acquire(base, "state")?;
        let value =
            serde_json::to_value(state).map_err(|e| DomainError::Internal(e.to_string()))?;
        atomic_write_text(&Self::state_file(base), &json_text(&value)?, true)
    }

    fn load_config(&self, base: &Path) -> Config {
        let value = read_json(&Self::config_file(base), Value::Object(Map::new()));
        parse_config(&value)
    }

    fn save_config(&self, base: &Path, config: &Config) -> Result<(), DomainError> {
        let guard = self.lock_for(base);
        let _lock = guard.lock().unwrap_or_else(|e| e.into_inner());
        let _file_lock = crate::locks::acquire(base, "state")?;
        let value = serde_json::json!({"zip_only": config.zip_only, "backup": config.backup});
        atomic_write_text(&Self::config_file(base), &json_text(&value)?, true)
    }

    fn can_rollback(&self, base: &Path, state: &StateMap, name: &str, zip_only: bool) -> bool {
        domain_can_rollback(state, base, name, zip_only)
    }

    fn update_state(
        &self,
        base: &Path,
        f: &mut dyn FnMut(&mut StateMap),
    ) -> Result<(), DomainError> {
        let guard = self.lock_for(base);
        let _lock = guard.lock().unwrap_or_else(|e| e.into_inner());
        let _file_lock = crate::locks::acquire(base, "state")?;
        let mut state = self.load_state(base);
        f(&mut state);
        let value =
            serde_json::to_value(&state).map_err(|e| DomainError::Internal(e.to_string()))?;
        atomic_write_text(&Self::state_file(base), &json_text(&value)?, true)
    }

    fn update_mapping(
        &self,
        base: &Path,
        f: &mut dyn FnMut(&mut Mapping),
    ) -> Result<(), DomainError> {
        let guard = self.lock_for(base);
        let _lock = guard.lock().unwrap_or_else(|e| e.into_inner());
        let _file_lock = crate::locks::acquire(base, "state")?;
        let mut mapping = self.load_mapping(base);
        f(&mut mapping);
        let value =
            serde_json::to_value(&mapping).map_err(|e| DomainError::Internal(e.to_string()))?;
        atomic_write_text(&base.join("repos.json"), &json_text(&value)?, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use repodeck_domain::models::{StateMap, set_local_sha};
    use serde_json::json;

    #[test]
    fn mapping_roundtrip_and_legacy() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsStateStore::new();
        assert!(store.load_mapping(dir.path()).is_empty());
        let mut mapping = Mapping::new();
        mapping.insert(
            "a".into(),
            MappingEntry {
                url: "https://github.com/o/r".into(),
                branch: Some("dev".into()),
                branch_explicit: Some(true),
            },
        );
        store.save_mapping(dir.path(), &mapping).unwrap();
        assert_eq!(store.load_mapping(dir.path()), mapping);

        fs::write(
            dir.path().join("repos.json"),
            r#"{"a":"https://github.com/o/r"}"#,
        )
        .unwrap();
        let loaded = store.load_mapping(dir.path());
        assert_eq!(loaded["a"].url, "https://github.com/o/r");
        assert_eq!(loaded["a"].branch, None);
    }

    #[test]
    fn state_roundtrip_and_corrupt_restore_bak() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsStateStore::new();
        let mut state = StateMap::new();
        set_local_sha(&mut state, "proj", "abc", false);
        store.save_state(dir.path(), &state).unwrap();
        assert_eq!(store.load_state(dir.path()), state);

        let fp = dir.path().join(".ghreposync/state.json");
        fs::write(&fp, "{{{").unwrap();
        assert_eq!(store.load_state(dir.path()), state);
        assert_eq!(store.load_state(dir.path()), state);
        assert!(fp.exists());
        let corrupt: Vec<_> = fs::read_dir(fp.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("state.json.corrupt-")
            })
            .collect();
        assert_eq!(corrupt.len(), 1);
    }

    #[test]
    fn legacy_alldown_migrates_to_ghreposync() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join(".alldown");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("state.json"), r#"{"proj":{"dir_sha":"abc"}}"#).unwrap();
        fs::write(legacy.join("config.json"), r#"{"zip_only":true}"#).unwrap();
        let store = FsStateStore::new();
        let state = store.load_state(dir.path());
        assert_eq!(state["proj"]["dir_sha"], json!("abc"));
        assert_eq!(
            store.load_config(dir.path()),
            Config {
                zip_only: true,
                backup: true
            }
        );
        assert!(!legacy.exists());
        assert!(dir.path().join(".ghreposync/state.json").exists());
    }

    #[test]
    fn config_does_not_coerce_strings() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".ghreposync")).unwrap();
        fs::write(
            dir.path().join(".ghreposync/config.json"),
            r#"{"zip_only":"false","backup":"0"}"#,
        )
        .unwrap();
        let store = FsStateStore::new();
        assert_eq!(store.load_config(dir.path()), Config::default());
    }

    #[test]
    fn symlink_state_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("state.json"), r#"{"p":{"dir_sha":"bad"}}"#).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, dir.path().join(".ghreposync")).unwrap();
        let store = FsStateStore::new();
        assert!(store.load_state(dir.path()).is_empty());
        assert!(store.save_state(dir.path(), &StateMap::new()).is_err());
    }
}
