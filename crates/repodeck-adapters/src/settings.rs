use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::Mutex;

use regex::Regex;
use repodeck_application::ports::SettingsStore;
use repodeck_domain::errors::DomainError;

static TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]{1,255}$").unwrap());
static REMOTE_TOKEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]{16,255}$").unwrap());

/// Leitura/escrita do `.env` local, com fallback para variáveis legadas.
pub struct FsSettings {
    env_path: PathBuf,
    token_override: Mutex<Option<Option<String>>>,
}

impl FsSettings {
    pub fn new(env_path: impl Into<PathBuf>) -> Self {
        Self {
            env_path: env_path.into(),
            token_override: Mutex::new(None),
        }
    }

    pub fn default_path() -> PathBuf {
        std::env::current_dir()
            .map(|dir| dir.join(".env"))
            .unwrap_or_else(|_| PathBuf::from(".env"))
    }

    fn file_env_map(&self) -> Vec<(String, String)> {
        let Ok(text) = fs::read_to_string(&self.env_path) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((name, value)) = trimmed.split_once('=') else {
                continue;
            };
            let name = name.trim().strip_prefix("export ").unwrap_or(name.trim());
            let value = value.trim();
            let unquoted = if value.len() >= 2
                && ((value.starts_with('"') && value.ends_with('"'))
                    || (value.starts_with('\'') && value.ends_with('\'')))
            {
                &value[1..value.len() - 1]
            } else {
                value
            };
            out.push((name.trim().to_string(), unquoted.to_string()));
        }
        out
    }

    fn env_value(&self, canonical: &str, legacy: &[&str], default: &str) -> String {
        for name in std::iter::once(canonical).chain(legacy.iter().copied()) {
            if let Ok(value) = std::env::var(name)
                && !value.trim().is_empty()
            {
                return value.trim().to_string();
            }
            if let Some((_, value)) = self.file_env_map().into_iter().find(|(key, _)| key == name)
                && !value.trim().is_empty()
            {
                return value.trim().to_string();
            }
        }
        default.to_string()
    }

    fn set_env_value(&self, key: &str, value: Option<&str>) -> Result<(), DomainError> {
        if fs::symlink_metadata(&self.env_path)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(DomainError::BadRequest(".env não pode ser symlink.".into()));
        }
        let existing = fs::read_to_string(&self.env_path).unwrap_or_default();
        let mut lines: Vec<String> = Vec::new();
        let mut found = false;
        for line in existing.lines() {
            let stripped = line.trim();
            if stripped.is_empty() || stripped.starts_with('#') || !line.contains('=') {
                lines.push(line.to_string());
                continue;
            }
            let name = stripped
                .split_once('=')
                .map(|(n, _)| n.trim())
                .unwrap_or("");
            if name == key {
                found = true;
                if let Some(value) = value {
                    lines.push(format!("{key}={value}"));
                }
            } else {
                lines.push(line.to_string());
            }
        }
        if !found && let Some(value) = value {
            lines.push(format!("{key}={value}"));
        }
        let filtered: Vec<String> = lines
            .into_iter()
            .filter(|line| !line.trim().is_empty())
            .collect();
        let mut text = filtered.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        atomic_write_secret(&self.env_path, &text)
    }

    fn write_token(&self, token: Option<&str>) -> Result<(), DomainError> {
        self.set_env_value("GITHUB_TOKEN", token)?;
        let mut guard = self
            .token_override
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = Some(token.map(ToString::to_string));
        Ok(())
    }
}

fn atomic_write_secret(path: &Path, text: &str) -> Result<(), DomainError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| DomainError::Io(e.to_string()))?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".env.tmp-")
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
    tmp.persist(path)
        .map_err(|e| DomainError::Io(e.error.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    if let Ok(dir) = OpenOptions::new().read(true).open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

impl SettingsStore for FsSettings {
    fn github_token(&self) -> String {
        if let Some(value) = self
            .token_override
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            return value.unwrap_or_default();
        }
        self.env_value("GITHUB_TOKEN", &[], "")
    }

    fn set_github_token(&self, token: &str) -> Result<(), DomainError> {
        let raw = token.trim();
        if !TOKEN_RE.is_match(raw) {
            return Err(DomainError::BadRequest(
                "Token inválido: use letras, números, _ e - (sem espaços).".into(),
            ));
        }
        self.write_token(Some(raw))
    }

    fn clear_github_token(&self) -> Result<(), DomainError> {
        self.write_token(None)
    }

    fn allow_remote(&self) -> Result<bool, DomainError> {
        let raw = self.env_value(
            "REPODECK_ALLOW_REMOTE",
            &["GHREPOSYNC_ALLOW_REMOTE", "ALLDOWN_ALLOW_REMOTE"],
            "0",
        );
        match raw.as_str() {
            "0" => Ok(false),
            "1" => Ok(true),
            _ => Err(DomainError::Internal(format!(
                "REPODECK_ALLOW_REMOTE (ou GHREPOSYNC_ALLOW_REMOTE/ALLDOWN_ALLOW_REMOTE legado) deve ser '0' ou '1', recebido {raw:?}"
            ))),
        }
    }

    fn remote_token(&self) -> String {
        self.env_value(
            "REPODECK_REMOTE_TOKEN",
            &["GHREPOSYNC_REMOTE_TOKEN", "ALLDOWN_REMOTE_TOKEN"],
            "",
        )
    }

    fn host(&self) -> String {
        let host = self.env_value(
            "REPODECK_HOST",
            &["GHREPOSYNC_HOST", "ALLDOWN_HOST"],
            "127.0.0.1",
        );
        if host.is_empty() {
            "127.0.0.1".to_string()
        } else {
            host
        }
    }

    fn port(&self) -> Result<u16, DomainError> {
        let raw = self.env_value(
            "REPODECK_PORT",
            &["GHREPOSYNC_PORT", "REPOREFRESH_PORT", "ALLDOWN_PORT"],
            "",
        );
        if raw.is_empty() {
            return Ok(8000);
        }
        let port: i64 = raw
            .parse()
            .map_err(|_| DomainError::BadRequest(format!("Porta inválida: {raw:?}")))?;
        if !(1024..=65535).contains(&port) {
            return Err(DomainError::BadRequest(format!(
                "Porta fora de 1024-65535: {port}"
            )));
        }
        Ok(port as u16)
    }

    fn log_file(&self) -> Option<PathBuf> {
        let raw = self.env_value(
            "REPODECK_LOG_FILE",
            &["GHREPOSYNC_LOG_FILE", "ALLDOWN_LOG_FILE"],
            "",
        );
        if raw.is_empty() {
            None
        } else if let Some(rest) = raw.strip_prefix("~/") {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(rest))
                .or_else(|| Some(PathBuf::from(raw)))
        } else {
            Some(PathBuf::from(raw))
        }
    }

    fn validate(&self) -> Result<(), DomainError> {
        let remote = self.allow_remote()?;
        if remote && !REMOTE_TOKEN_RE.is_match(&self.remote_token()) {
            return Err(DomainError::Internal(
                "REPODECK_ALLOW_REMOTE=1 exige REPODECK_REMOTE_TOKEN de 16+ caracteres \
                 (ou GHREPOSYNC_REMOTE_TOKEN legado; letras, números, _ ou -): segredo compartilhado das chamadas /api/*."
                    .into(),
            ));
        }
        let token = self.github_token();
        if token.chars().any(char::is_whitespace) {
            return Err(DomainError::Internal(
                "GITHUB_TOKEN malformado: contém espaços".into(),
            ));
        }
        if let Some(log_file) = self.log_file()
            && let Some(parent) = log_file.parent()
        {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::Internal(format!("REPODECK_LOG_FILE inválido: {e}")))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_in(dir: &Path) -> FsSettings {
        FsSettings::new(dir.join(".env"))
    }

    #[test]
    fn env_com_aspas_e_malformado() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(".env"),
            "GITHUB_TOKEN=\"ghp_abc123\"\nexport REPODECK_PORT='8126'\n",
        )
        .unwrap();
        let settings = settings_in(dir.path());
        assert_eq!(settings.github_token(), "ghp_abc123");
        assert_eq!(settings.port().unwrap(), 8126);
    }

    #[test]
    fn token_write_and_clear_preserve_other_lines() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(".env"),
            "GHREPOSYNC_PORT=8000\nGITHUB_TOKEN=\n",
        )
        .unwrap();
        let settings = settings_in(dir.path());
        assert!(settings.set_github_token("ghp_abc123").is_ok());
        assert_eq!(settings.github_token(), "ghp_abc123");
        let text = fs::read_to_string(dir.path().join(".env")).unwrap();
        assert!(text.contains("GITHUB_TOKEN=ghp_abc123"));
        assert!(text.contains("GHREPOSYNC_PORT=8000"));
        settings.clear_github_token().unwrap();
        assert_eq!(settings.github_token(), "");
        let text = fs::read_to_string(dir.path().join(".env")).unwrap();
        assert!(!text.contains("GITHUB_TOKEN"));
        assert!(text.contains("GHREPOSYNC_PORT=8000"));
    }

    #[test]
    fn rejects_token_with_space() {
        let dir = tempfile::tempdir().unwrap();
        let settings = settings_in(dir.path());
        assert!(settings.set_github_token("ghp_abc 123").is_err());
        assert!(!dir.path().join(".env").exists());
    }

    #[test]
    fn legacy_env_fallback_and_validation() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(".env"),
            "ALLDOWN_ALLOW_REMOTE=1\nALLDOWN_REMOTE_TOKEN=segredo-legado-1234\nREPOREFRESH_PORT=8123\nALLDOWN_HOST=0.0.0.0\n",
        )
        .unwrap();
        let settings = settings_in(dir.path());
        assert!(settings.allow_remote().unwrap());
        assert_eq!(settings.remote_token(), "segredo-legado-1234");
        assert_eq!(settings.port().unwrap(), 8123);
        assert_eq!(settings.host(), "0.0.0.0");
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn remote_requires_strong_token() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".env"), "REPODECK_ALLOW_REMOTE=1\n").unwrap();
        let settings = settings_in(dir.path());
        assert!(settings.validate().is_err());
    }

    #[test]
    fn canonical_repodeck_env_vars_and_legacy_fallback() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(".env"),
            "REPODECK_ALLOW_REMOTE=1\nREPODECK_REMOTE_TOKEN=segredo-novo-1234\nREPODECK_PORT=8124\nREPODECK_HOST=127.0.0.1\nREPODECK_LOG_FILE=repodeck.log\n",
        )
        .unwrap();
        let settings = settings_in(dir.path());
        assert!(settings.allow_remote().unwrap());
        assert_eq!(settings.remote_token(), "segredo-novo-1234");
        assert_eq!(settings.port().unwrap(), 8124);
        assert_eq!(settings.host(), "127.0.0.1");
        assert_eq!(settings.log_file().unwrap(), PathBuf::from("repodeck.log"));
        assert!(settings.validate().is_ok());
        // GHREPOSYNC_* continua aceito como fallback legado
        let dir2 = tempfile::tempdir().unwrap();
        fs::write(dir2.path().join(".env"), "GHREPOSYNC_PORT=8125\n").unwrap();
        assert_eq!(settings_in(dir2.path()).port().unwrap(), 8125);
    }
}
