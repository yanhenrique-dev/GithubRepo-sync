use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use repodeck_domain::errors::DomainError;

pub(crate) struct FileLock {
    file: File,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = fs2::FileExt::unlock(&self.file);
    }
}

fn lock_dir() -> Result<PathBuf, DomainError> {
    let dir = if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        PathBuf::from(runtime).join("repodeck-locks")
    } else if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(home).join(".cache").join("repodeck-locks")
    } else {
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_else(|_| "user".into())
            .replace(['/', '\\'], "_");
        std::env::temp_dir().join(format!("repodeck-locks-{user}"))
    };
    fs::create_dir_all(&dir).map_err(|e| DomainError::Io(e.to_string()))?;
    let meta = fs::symlink_metadata(&dir).map_err(|e| DomainError::Io(e.to_string()))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(DomainError::BadRequest(format!(
            "diretório de locks inválido: {}",
            dir.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| DomainError::Io(e.to_string()))?;
    }
    Ok(dir)
}

pub(crate) fn lock_path(base: &Path, scope: &str) -> Result<PathBuf, DomainError> {
    let canonical = fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
    let mut hasher = DefaultHasher::new();
    canonical.hash(&mut hasher);
    scope.hash(&mut hasher);
    Ok(lock_dir()?.join(format!("{:016x}.lock", hasher.finish())))
}

pub(crate) fn acquire(base: &Path, scope: &str) -> Result<FileLock, DomainError> {
    let path = lock_path(base, scope)?;
    let meta = fs::symlink_metadata(&path).ok();
    if meta.as_ref().is_some_and(|m| m.file_type().is_symlink()) {
        return Err(DomainError::BadRequest("lock não pode ser symlink.".into()));
    }
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| DomainError::Io(e.to_string()))?;
    if !file
        .metadata()
        .map(|m| m.file_type().is_file())
        .unwrap_or(false)
    {
        return Err(DomainError::BadRequest(
            "lock não é arquivo regular.".into(),
        ));
    }
    fs2::FileExt::lock_exclusive(&file).map_err(|e| DomainError::Io(e.to_string()))?;
    Ok(FileLock { file })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_path_e_estavel_e_fora_da_base() {
        let dir = tempfile::tempdir().unwrap();
        let a = lock_path(dir.path(), "state").unwrap();
        let b = lock_path(dir.path(), "state").unwrap();
        let c = lock_path(dir.path(), "artifact:repo").unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(!a.starts_with(dir.path()));
    }
}
