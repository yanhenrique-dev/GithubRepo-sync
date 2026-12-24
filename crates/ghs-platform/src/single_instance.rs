use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Garante uma única instância do app por usuário/sessão usando lock de arquivo
/// do SO (fs2). O lock é liberado automaticamente quando o processo termina.
pub struct SingleInstance {
    file: File,
    path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlreadyRunning;

impl SingleInstance {
    pub fn acquire_default() -> Result<Self, AlreadyRunning> {
        Self::acquire(&default_lock_path())
    }

    pub fn acquire(path: &Path) -> Result<Self, AlreadyRunning> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)
            .map_err(|_| AlreadyRunning)?;
        if fs2::FileExt::try_lock_exclusive(&file).is_err() {
            return Err(AlreadyRunning);
        }
        let _ = file.set_len(0);
        let _ = file.seek(SeekFrom::Start(0));
        let _ = writeln!(file, "{}", std::process::id());
        let _ = file.flush();
        Ok(Self {
            file,
            path: path.to_path_buf(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        let _ = fs2::FileExt::unlock(&self.file);
    }
}

pub fn default_lock_path() -> PathBuf {
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(runtime).join("githubreposync.lock");
    }
    std::env::temp_dir().join(format!("githubreposync-{}.lock", user_id_suffix()))
}

fn user_id_suffix() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "user".into())
        .replace(['/', '\\'], "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_exclusivo_e_liberado_no_drop() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.lock");
        let first = SingleInstance::acquire(&path).expect("primeira instância");
        assert!(SingleInstance::acquire(&path).is_err());
        drop(first);
        let second = SingleInstance::acquire(&path).expect("após liberar");
        assert_eq!(second.path(), path);
    }
}
