use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Preferências de UI persistidas em XDG_CONFIG_HOME/repodeck/ui.json.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UiPrefs {
    pub dark: bool,
    pub auto_scan: bool,
    pub shortcuts: bool,
    pub base_path: String,
    pub filter: String,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            dark: true,
            auto_scan: true,
            shortcuts: true,
            base_path: String::new(),
            filter: "all".to_string(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(xdg).join("repodeck");
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".config").join("repodeck")
}

pub fn prefs_path() -> PathBuf {
    config_dir().join("ui.json")
}

pub fn prefs_path_in(config_home: &Path) -> PathBuf {
    config_home.join("repodeck").join("ui.json")
}

pub fn legacy_prefs_path() -> PathBuf {
    let base = if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(xdg)
    } else {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".config")
    };
    base.join("githubreposync").join("ui.json")
}

pub fn load_prefs() -> UiPrefs {
    let path = prefs_path();
    if path.exists() {
        load_prefs_from(&path)
    } else {
        load_prefs_from(&legacy_prefs_path())
    }
}

pub fn load_prefs_from(path: &Path) -> UiPrefs {
    let Ok(text) = fs::read_to_string(path) else {
        return UiPrefs::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_prefs(prefs: &UiPrefs) -> Result<(), String> {
    save_prefs_to(&prefs_path(), prefs)
}

pub fn save_prefs_to(path: &Path, prefs: &UiPrefs) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "prefs path sem diretório".to_string())?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())? + "\n";
    let mut tmp = tempfile::Builder::new()
        .prefix("ui.json.")
        .suffix(".tmp")
        .tempfile_in(parent)
        .map_err(|e| e.to_string())?;
    use std::io::Write;
    tmp.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_e_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = prefs_path_in(dir.path());
        assert_eq!(load_prefs_from(&path), UiPrefs::default());
        let prefs = UiPrefs {
            dark: false,
            auto_scan: false,
            shortcuts: false,
            base_path: "/tmp/repos".into(),
            filter: "behind".into(),
        };
        save_prefs_to(&path, &prefs).unwrap();
        assert_eq!(load_prefs_from(&path), prefs);
        assert!(path.ends_with("repodeck/ui.json"));
    }

    #[test]
    fn json_invalido_volta_ao_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = prefs_path_in(dir.path());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "not-json{{{").unwrap();
        assert_eq!(load_prefs_from(&path), UiPrefs::default());
    }
}
