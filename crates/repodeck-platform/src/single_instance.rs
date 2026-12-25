use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Garante uma única instância do app por usuário/sessão usando lock de arquivo
/// do SO (fs2). O lock é liberado automaticamente quando o processo termina.
pub struct SingleInstance {
    file: File,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcquireError {
    AlreadyRunning,
    Io(String),
}

impl std::fmt::Display for AcquireError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyRunning => write!(f, "já está em execução"),
            Self::Io(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for AcquireError {}

impl SingleInstance {
    pub fn acquire_default() -> Result<Self, AcquireError> {
        Self::acquire(&default_lock_path())
    }

    pub fn acquire(path: &Path) -> Result<Self, AcquireError> {
        if let Some(parent) = path.parent() {
            ensure_private_dir(parent)?;
        }
        let mut options = OpenOptions::new();
        options.create(true).read(true).write(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW);
        }
        let mut file = options
            .open(path)
            .map_err(|err| AcquireError::Io(err.to_string()))?;
        let meta = file
            .metadata()
            .map_err(|err| AcquireError::Io(err.to_string()))?;
        if !meta.file_type().is_file() {
            return Err(AcquireError::Io(format!(
                "lock não é arquivo regular: {}",
                path.display()
            )));
        }
        if let Err(err) = fs2::FileExt::try_lock_exclusive(&file) {
            return Err(if err.kind() == std::io::ErrorKind::WouldBlock {
                AcquireError::AlreadyRunning
            } else {
                AcquireError::Io(err.to_string())
            });
        }
        let _ = file.set_len(0);
        let _ = file.seek(SeekFrom::Start(0));
        let _ = writeln!(file, "{}", std::process::id());
        let _ = file.flush();
        Ok(Self { file })
    }
}

fn ensure_private_dir(dir: &Path) -> Result<(), AcquireError> {
    fs::create_dir_all(dir).map_err(|err| AcquireError::Io(err.to_string()))?;
    let meta = fs::symlink_metadata(dir).map_err(|err| AcquireError::Io(err.to_string()))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(AcquireError::Io(format!(
            "diretório de lock inválido: {}",
            dir.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|err| AcquireError::Io(err.to_string()))?;
    }
    Ok(())
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        let _ = fs2::FileExt::unlock(&self.file);
    }
}

fn lock_path_for(runtime: Option<&Path>, home: Option<&Path>, temp: &Path) -> PathBuf {
    if let Some(runtime) = runtime {
        return runtime.join("repodeck").join("instance.lock");
    }
    if let Some(home) = home {
        return home.join(".cache").join("repodeck").join("instance.lock");
    }
    temp.join(format!("repodeck-{}", user_id_suffix()))
        .join("instance.lock")
}

pub fn default_lock_path() -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    lock_path_for(runtime.as_deref(), home.as_deref(), &std::env::temp_dir())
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
        assert!(matches!(
            SingleInstance::acquire(&path),
            Err(AcquireError::AlreadyRunning)
        ));
        drop(first);
        SingleInstance::acquire(&path).expect("após liberar");
    }

    #[test]
    fn lock_path_for_prioriza_runtime_depois_home_depois_temp() {
        let runtime = Path::new("/run/user/1000");
        let home = Path::new("/home/u");
        let temp = Path::new("/tmp");
        assert_eq!(
            lock_path_for(Some(runtime), Some(home), temp),
            runtime.join("repodeck").join("instance.lock")
        );
        assert_eq!(
            lock_path_for(None, Some(home), temp),
            home.join(".cache").join("repodeck").join("instance.lock")
        );
        assert!(lock_path_for(None, None, temp).starts_with(temp));
    }

    #[cfg(unix)]
    #[test]
    fn nao_segue_symlink_no_lock() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("alvo.txt");
        fs::write(&target, "conteudo").unwrap();
        let link = dir.path().join("app.lock");
        symlink(&target, &link).unwrap();
        assert!(matches!(
            SingleInstance::acquire(&link),
            Err(AcquireError::Io(_))
        ));
        assert_eq!(fs::read_to_string(&target).unwrap(), "conteudo");
    }
}
