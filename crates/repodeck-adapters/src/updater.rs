use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use async_trait::async_trait;
use chrono::Utc;
use futures::StreamExt;
use repodeck_application::ports::{
    ArtifactUpdater, RollbackResult, StateStore, UpdateArtifactResult,
};
use repodeck_application::progress::ProgressBus;
use repodeck_domain::errors::DomainError;
use repodeck_domain::models::{UpdateStats, set_local_sha};
use repodeck_domain::validation::{is_generated_backup_name, validate_name};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue, USER_AGENT};
use reqwest::redirect::Policy;
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};
use url::Url;

const ALLOWED_TOKEN_HOSTS: &[&str] = &["api.github.com", "codeload.github.com"];
const ALLOWED_DOWNLOAD_HOSTS: &[&str] = &[
    "api.github.com",
    "codeload.github.com",
    "github.com",
    "www.github.com",
    "objects.githubusercontent.com",
    "raw.githubusercontent.com",
];
const TRUSTED_DOWNLOAD_HOSTS: &[&str] = &["codeload.github.com"];
const BLOCKED_HOSTNAMES: &[&str] = &[
    "localhost",
    "localhost.localdomain",
    "metadata.google.internal",
];
const BLOCKED_HOST_SUFFIXES: &[&str] = &[".localhost", ".local", ".internal"];
const MAX_BYTES: u64 = 500 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_ENTRIES: usize = 50_000;
const MAX_TOTAL_UNCOMPRESSED: u64 = 2 * 1024 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;
fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ipv4(v4);
            }
            let segments = v6.segments();
            let global_unicast = (segments[0] & 0xe000) == 0x2000;
            global_unicast
                && !v6.is_loopback()
                && !v6.is_unspecified()
                && !v6.is_multicast()
                && (segments[0] & 0xffc0) != 0xfe80
                && (segments[0] & 0xfe00) != 0xfc00
        }
    }
}

fn is_public_ipv4(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    !(v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_multicast()
        || v4.is_broadcast()
        || v4.is_documentation()
        || (o[0] == 100 && (o[1] & 0xc0) == 64)
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
        || (o[0] == 192 && o[1] == 0 && o[2] == 2)
        || (o[0] == 198 && o[1] == 51 && o[2] == 100)
        || (o[0] == 203 && o[1] == 0 && o[2] == 113))
}

fn fsync_dir(parent: &Path) {
    if let Ok(dir) = OpenOptions::new().read(true).open(parent) {
        let _ = dir.sync_all();
    }
}

fn validate_zip_entry(filename: &str) -> Result<PathBuf, DomainError> {
    if filename.is_empty() || filename.contains('\0') {
        return Err(DomainError::BadRequest(format!(
            "entrada de zip inválida: {filename:?}"
        )));
    }
    let norm = filename.replace('\\', "/");
    if norm.starts_with('/') {
        return Err(DomainError::BadRequest(format!(
            "entrada absoluta no zip: {filename:?}"
        )));
    }
    let bytes = norm.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(DomainError::BadRequest(format!(
            "entrada absoluta no zip: {filename:?}"
        )));
    }
    if norm.split('/').any(|part| part == "..") {
        return Err(DomainError::BadRequest(format!(
            "path traversal no zip: {filename:?}"
        )));
    }
    let path = PathBuf::from(&norm);
    for component in path.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            _ => {
                return Err(DomainError::BadRequest(format!(
                    "path traversal no zip: {filename:?}"
                )));
            }
        }
    }
    Ok(path)
}

pub fn is_within(base: &Path, target: &Path) -> bool {
    let base_real = fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
    let target_real = fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    target_real == base_real || target_real.starts_with(&base_real)
}

pub fn confine(base: &Path, leaf: &str) -> Result<PathBuf, DomainError> {
    let base_real = fs::canonicalize(base)
        .map_err(|_| DomainError::BadRequest(format!("caminho inválido: {leaf:?}")))?;
    let leaf_path = Path::new(leaf);
    if leaf_path
        .components()
        .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(DomainError::BadRequest(format!(
            "caminho escapa a base: {leaf:?}"
        )));
    }
    let candidate = base_real.join(leaf_path);
    if let Ok(meta) = fs::symlink_metadata(&candidate)
        && meta.file_type().is_symlink()
    {
        return Err(DomainError::BadRequest(format!(
            "caminho é symlink: {leaf:?}"
        )));
    }
    if let Ok(resolved) = fs::canonicalize(&candidate) {
        if resolved != base_real && !resolved.starts_with(&base_real) {
            return Err(DomainError::BadRequest(format!(
                "caminho escapa a base: {leaf:?}"
            )));
        }
        return Ok(resolved);
    }
    if !candidate.starts_with(&base_real) {
        return Err(DomainError::BadRequest(format!(
            "caminho escapa a base: {leaf:?}"
        )));
    }
    Ok(candidate)
}

fn remove_path(path: &Path) -> std::io::Result<()> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() || meta.is_file() {
        fs::remove_file(path)
    } else if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        Ok(())
    }
}

fn move_atomic(src: &Path, dst: &Path) -> Result<(), DomainError> {
    match fs::rename(src, dst) {
        Ok(()) => {
            if let Some(parent) = dst.parent() {
                fsync_dir(parent);
            }
            Ok(())
        }
        Err(err) => {
            #[cfg(unix)]
            if err.raw_os_error() == Some(18) {
                return Err(DomainError::Io(
                    "troca cross-filesystem não é atômica".into(),
                ));
            }
            Err(DomainError::Io(err.to_string()))
        }
    }
}

fn stamp() -> String {
    format!(
        "{}-{}",
        Utc::now().format("%Y%m%d-%H%M%S-%6f"),
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    )
}

fn journal_path(base: &Path, name: &str) -> PathBuf {
    base.join(format!(".ghreposync-journal-{name}.json"))
}

fn write_journal(base: &Path, name: &str, payload: &Value) -> Result<(), DomainError> {
    let fp = journal_path(base, name);
    let mut tmp = tempfile::Builder::new()
        .prefix(&format!(
            "{}.",
            fp.file_name().unwrap_or_default().to_string_lossy()
        ))
        .suffix(".tmp")
        .tempfile_in(base)
        .map_err(|e| DomainError::Io(e.to_string()))?;
    let text = format!(
        "{}\n",
        serde_json::to_string(payload).map_err(|e| DomainError::Io(e.to_string()))?
    );
    tmp.write_all(text.as_bytes())
        .map_err(|e| DomainError::Io(e.to_string()))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| DomainError::Io(e.to_string()))?;
    tmp.persist(&fp)
        .map_err(|e| DomainError::Io(e.error.to_string()))?;
    fsync_dir(base);
    Ok(())
}

fn clear_journal_file(fp: &Path, base: &Path) {
    let _ = fs::remove_file(fp);
    fsync_dir(base);
}

fn clear_journal(base: &Path, name: &str) {
    clear_journal_file(&journal_path(base, name), base);
}

fn cleanup_old_swaps(base: &Path, name: &str) {
    let prefixes = [
        format!(".{name}.ghreposync-old-"),
        format!(".{name}.zip.ghreposync-old-"),
        format!(".{name}.alldown-old-"),
        format!(".{name}.zip.alldown-old-"),
    ];
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name().to_string_lossy().to_string();
        if !prefixes.iter().any(|prefix| file_name.starts_with(prefix)) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if is_within(base, &path) {
            let _ = remove_path(&path);
        }
    }
}

fn unique_backup(base: &Path, name: &str, suffix: &str) -> Result<PathBuf, DomainError> {
    for _ in 0..20 {
        let cand = base.join(format!("{name}{suffix}.bak-{}", stamp()));
        if fs::symlink_metadata(&cand).is_err() {
            return confine(base, &cand.file_name().unwrap().to_string_lossy());
        }
    }
    Err(DomainError::Internal(
        "não foi possível gerar backup único".into(),
    ))
}

fn unique_swap_path(base: &Path, name: &str, suffix: &str) -> Result<PathBuf, DomainError> {
    for _ in 0..20 {
        let cand = base.join(format!(".{name}{suffix}.ghreposync-old-{}", stamp()));
        if fs::symlink_metadata(&cand).is_err() {
            return confine(base, &cand.file_name().unwrap().to_string_lossy());
        }
    }
    Err(DomainError::Internal(
        "não foi possível gerar caminho temporário".into(),
    ))
}

fn list_backups(base: &Path, name: &str, zip_only: bool) -> Vec<PathBuf> {
    if !base.is_dir() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(base) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        if !is_generated_backup_name(&file_name, name, zip_only) {
            continue;
        }
        if zip_only && !meta.is_file() {
            continue;
        }
        if !zip_only && !meta.is_dir() {
            continue;
        }
        if !is_within(base, &path) {
            continue;
        }
        out.push(path);
    }
    out.sort_by(|a, b| {
        b.file_name()
            .unwrap_or_default()
            .cmp(a.file_name().unwrap_or_default())
    });
    out
}

fn prune_backups(base: &Path, name: &str, zip_only: bool) {
    let backups = list_backups(base, name, zip_only);
    if backups.len() <= 2 {
        return;
    }
    for stale in &backups[1..backups.len() - 1] {
        let _ = remove_path(stale);
    }
}

fn dir_bytes(path: &Path) -> u64 {
    let mut total = 0;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            total += dir_bytes(&p);
        } else if meta.is_file() {
            total += meta.len();
        }
    }
    total
}

pub fn extract_root(zip_path: &Path, dest: &Path) -> Result<PathBuf, DomainError> {
    fs::create_dir_all(dest).map_err(|e| DomainError::Io(e.to_string()))?;
    let file =
        File::open(zip_path).map_err(|e| DomainError::BadRequest(format!("zip ilegível: {e}")))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|_| DomainError::BadRequest("Arquivo baixado não é um .zip válido".into()))?;
    if archive.len() > MAX_ENTRIES {
        return Err(DomainError::BadRequest(format!(
            "Zip com entradas demais ({})",
            archive.len()
        )));
    }
    let mut total_size: u64 = 0;
    let mut entries: Vec<(usize, PathBuf, bool, u64)> = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let entry = archive
            .by_index_raw(index)
            .map_err(|e| DomainError::BadRequest(format!("zip inválido: {e}")))?;
        total_size = total_size.saturating_add(entry.size());
        if total_size > MAX_TOTAL_UNCOMPRESSED {
            return Err(DomainError::BadRequest(
                "Zip grande demais descomprimido".into(),
            ));
        }
        let rel = validate_zip_entry(entry.name())?;
        let target = dest.join(&rel);
        let normalized: PathBuf = target
            .components()
            .filter(|c| !matches!(c, Component::CurDir))
            .collect();
        if !normalized.starts_with(dest) {
            return Err(DomainError::BadRequest(format!(
                "entrada escapa o destino: {:?}",
                entry.name()
            )));
        }
        entries.push((index, rel, entry.is_dir(), entry.size()));
    }
    let mut written: u64 = 0;
    let mut buffer = vec![0u8; 1024 * 1024];
    for (index, rel, is_dir, _size) in entries {
        let target = dest.join(&rel);
        if is_dir {
            fs::create_dir_all(&target).map_err(|e| DomainError::Io(e.to_string()))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| DomainError::Io(e.to_string()))?;
        }
        let mut entry = archive
            .by_index(index)
            .map_err(|e| DomainError::BadRequest(format!("zip inválido: {e}")))?;
        let mut out = File::create(&target).map_err(|e| DomainError::Io(e.to_string()))?;
        loop {
            let read = entry
                .read(&mut buffer)
                .map_err(|e| DomainError::Io(e.to_string()))?;
            if read == 0 {
                break;
            }
            written = written.saturating_add(read as u64);
            if written > MAX_TOTAL_UNCOMPRESSED {
                return Err(DomainError::BadRequest(
                    "Zip grande demais descomprimido".into(),
                ));
            }
            out.write_all(&buffer[..read])
                .map_err(|e| DomainError::Io(e.to_string()))?;
        }
    }
    let children: Vec<_> = fs::read_dir(dest)
        .map_err(|e| DomainError::Io(e.to_string()))?
        .flatten()
        .collect();
    if children.len() == 1 {
        let only = children[0].path();
        if only.is_dir() {
            return Ok(only);
        }
    }
    Ok(dest.to_path_buf())
}

pub struct DownloadedZip {
    pub path: PathBuf,
    pub _tempdir: tempfile::TempDir,
    pub stats: UpdateStats,
}

pub struct FsArtifactUpdater {
    state: Arc<dyn StateStore>,
    progress: Arc<ProgressBus>,
    http: Client,
    locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
}

struct ArtifactLock {
    _memory: OwnedMutexGuard<()>,
    _file: crate::locks::FileLock,
}

impl FsArtifactUpdater {
    pub fn new(state: Arc<dyn StateStore>, progress: Arc<ProgressBus>) -> Self {
        let http = Client::builder()
            .redirect(Policy::none())
            .build()
            .expect("reqwest client");
        Self {
            state,
            progress,
            http,
            locks: Mutex::new(HashMap::new()),
        }
    }

    async fn lock_for(&self, base: &Path, name: &str) -> Result<ArtifactLock, DomainError> {
        validate_name(name)?;
        let key = format!(
            "{}|{name}",
            fs::canonicalize(base)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| base.to_string_lossy().to_string())
        );
        let lock = {
            let mut locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());
            if locks.len() >= 256 && !locks.contains_key(&key) {
                locks.retain(|_, lock| Arc::strong_count(lock) > 1);
            }
            locks
                .entry(key)
                .or_insert_with(|| Arc::new(AsyncMutex::new(())))
                .clone()
        };
        let memory = lock.lock_owned().await;
        let file = crate::locks::acquire(base, &format!("artifact:{name}"))?;
        Ok(ArtifactLock {
            _memory: memory,
            _file: file,
        })
    }

    async fn check_download_url(&self, raw: &str, what: &str) -> Result<String, DomainError> {
        let parsed = Url::parse(raw)
            .map_err(|_| DomainError::BadRequest(format!("{what} inválida (só https)")))?;
        if parsed.scheme() != "https" {
            return Err(DomainError::BadRequest(format!(
                "{what} inválida (só https)"
            )));
        }
        let host = parsed
            .host_str()
            .map(|h| h.to_ascii_lowercase())
            .unwrap_or_default();
        if host.is_empty() {
            return Err(DomainError::BadRequest(format!(
                "{what} inválida (só https)"
            )));
        }
        if let Some(port) = parsed.port()
            && port != 443
        {
            return Err(DomainError::BadRequest(format!(
                "{what} com porta não permitida"
            )));
        }
        if BLOCKED_HOSTNAMES.contains(&host.as_str())
            || BLOCKED_HOST_SUFFIXES
                .iter()
                .any(|suffix| host.ends_with(suffix))
        {
            return Err(DomainError::BadRequest(format!(
                "{what} com host bloqueado"
            )));
        }
        if let Ok(ip) = host.parse::<IpAddr>() {
            if !is_public_ip(ip) {
                return Err(DomainError::BadRequest(format!(
                    "{what} com IP privado/bloqueado"
                )));
            }
            if !ALLOWED_DOWNLOAD_HOSTS.contains(&host.as_str()) {
                return Err(DomainError::BadRequest(format!(
                    "{what} com host não permitido"
                )));
            }
            return Ok(host);
        }
        if !ALLOWED_DOWNLOAD_HOSTS.contains(&host.as_str()) {
            return Err(DomainError::BadRequest(format!(
                "{what} com host não permitido"
            )));
        }
        if !TRUSTED_DOWNLOAD_HOSTS.contains(&host.as_str()) {
            let addresses: Vec<_> = tokio::net::lookup_host((host.as_str(), 443))
                .await
                .map_err(|_| DomainError::BadRequest(format!("{what} não pôde ser resolvido")))?
                .collect();
            if addresses.is_empty() {
                return Err(DomainError::BadRequest(format!(
                    "{what} não pôde ser resolvido"
                )));
            }
            for addr in addresses {
                if !is_public_ip(addr.ip()) {
                    return Err(DomainError::BadRequest(format!(
                        "{what} resolve para IP privado/bloqueado"
                    )));
                }
            }
        }
        Ok(host)
    }

    async fn download_zip(
        &self,
        url: &str,
        token: &str,
        tmp_parent: Option<&Path>,
        progress_name: Option<&str>,
    ) -> Result<DownloadedZip, DomainError> {
        if let Some(name) = progress_name {
            self.progress.start(name, None);
        }
        let result = self
            .download_zip_inner(url, token, tmp_parent, progress_name)
            .await;
        match &result {
            Ok(_) => {
                if let Some(name) = progress_name {
                    self.progress.finish(name);
                }
            }
            Err(_) => {
                if let Some(name) = progress_name {
                    self.progress.fail(name);
                }
            }
        }
        result
    }

    async fn download_zip_inner(
        &self,
        url: &str,
        token: &str,
        tmp_parent: Option<&Path>,
        progress_name: Option<&str>,
    ) -> Result<DownloadedZip, DomainError> {
        // Hook de dual-run/testes (somente builds debug): permite servir um ZIP
        // local determinístico sem afetar builds release.
        #[cfg(debug_assertions)]
        if let Some(override_path) = std::env::var_os("REPODECK_TEST_DOWNLOAD_FILE")
            .or_else(|| std::env::var_os("GHS_TEST_DOWNLOAD_FILE"))
            .map(PathBuf::from)
        {
            let tempdir = match tmp_parent {
                Some(parent) => tempfile::Builder::new()
                    .prefix(".ghreposync-")
                    .tempdir_in(parent)
                    .map_err(|e| DomainError::Io(e.to_string()))?,
                None => tempfile::Builder::new()
                    .prefix(".ghreposync-")
                    .tempdir()
                    .map_err(|e| DomainError::Io(e.to_string()))?,
            };
            let tmp_path = tempdir.path().join("src.zip");
            let bytes = fs::copy(&override_path, &tmp_path)
                .map_err(|e| DomainError::Io(format!("test download override: {e}")))?;
            if bytes < 4 {
                return Err(DomainError::BadRequest(
                    "Download não é um .zip válido".into(),
                ));
            }
            let file = File::open(&tmp_path).map_err(|e| DomainError::Io(e.to_string()))?;
            zip::ZipArchive::new(file)
                .map_err(|_| DomainError::BadRequest("Download não é um .zip válido".into()))?;
            if let Some(name) = progress_name {
                self.progress.update(name, bytes, Some(bytes));
            }
            return Ok(DownloadedZip {
                path: tmp_path,
                _tempdir: tempdir,
                stats: UpdateStats {
                    download_bytes: Some(bytes),
                    download_secs: Some(1.0),
                    ..UpdateStats::default()
                },
            });
        }
        self.check_download_url(url, "URL").await?;
        let tempdir = match tmp_parent {
            Some(parent) => tempfile::Builder::new()
                .prefix(".ghreposync-")
                .tempdir_in(parent)
                .map_err(|e| DomainError::Io(e.to_string()))?,
            None => tempfile::Builder::new()
                .prefix(".ghreposync-")
                .tempdir()
                .map_err(|e| DomainError::Io(e.to_string()))?,
        };
        let tmp_path = tempdir.path().join("src.zip");
        let mut cur =
            Url::parse(url).map_err(|_| DomainError::BadRequest("URL inválida".into()))?;
        let deadline = Instant::now() + DOWNLOAD_TIMEOUT;
        let mut stats = UpdateStats::default();
        let mut completed = false;
        for _attempt in 0..=MAX_REDIRECTS {
            let host = self.check_download_url(cur.as_str(), "Redirect").await?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(DomainError::BadRequest(format!(
                    "Download passou de {:.0}s",
                    DOWNLOAD_TIMEOUT.as_secs_f64()
                )));
            }
            let mut headers = HeaderMap::new();
            headers.insert(USER_AGENT, HeaderValue::from_static("repodeck"));
            if !token.is_empty()
                && ALLOWED_TOKEN_HOSTS.contains(&host.as_str())
                && let Ok(value) = HeaderValue::from_str(&format!("Bearer {token}"))
            {
                headers.insert(AUTHORIZATION, value);
            }
            let request_timeout = remaining
                .min(Duration::from_secs(60))
                .max(Duration::from_millis(100));
            let response = self
                .http
                .get(cur.clone())
                .headers(headers)
                .timeout(request_timeout)
                .send()
                .await
                .map_err(|err| {
                    if err.is_timeout() {
                        DomainError::RemoteTimeout("Tempo esgotado no download.".into())
                    } else {
                        DomainError::RemoteFailed(format!("Falha de rede no download: {err}"))
                    }
                })?;
            let status = response.status();
            if matches!(
                status,
                StatusCode::MOVED_PERMANENTLY
                    | StatusCode::FOUND
                    | StatusCode::SEE_OTHER
                    | StatusCode::TEMPORARY_REDIRECT
                    | StatusCode::PERMANENT_REDIRECT
            ) {
                let location = response
                    .headers()
                    .get("location")
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| DomainError::BadRequest("Redirect sem Location".into()))?;
                cur = cur
                    .join(location)
                    .map_err(|_| DomainError::BadRequest("Redirect inválido".into()))?;
                continue;
            }
            if !status.is_success() {
                return Err(DomainError::RemoteFailed(format!("HTTP {status}")));
            }
            let announced: u64 = response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse().ok())
                .unwrap_or(0);
            if announced > MAX_BYTES {
                return Err(DomainError::BadRequest(format!(
                    "Download grande demais ({announced} bytes)"
                )));
            }
            if let Some(name) = progress_name {
                self.progress
                    .update(name, 0, (announced > 0).then_some(announced));
            }
            let started = Instant::now();
            let mut total: u64 = 0;
            let mut file = File::create(&tmp_path).map_err(|e| DomainError::Io(e.to_string()))?;
            let mut stream = response.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|err| {
                    DomainError::RemoteFailed(format!("Falha de rede no download: {err}"))
                })?;
                file.write_all(&chunk)
                    .map_err(|e| DomainError::Io(e.to_string()))?;
                total = total.saturating_add(chunk.len() as u64);
                if let Some(name) = progress_name {
                    self.progress
                        .update(name, total, (announced > 0).then_some(announced));
                }
                if total > MAX_BYTES {
                    return Err(DomainError::BadRequest(format!(
                        "Download passou de {MAX_BYTES} bytes"
                    )));
                }
                if started.elapsed() > DOWNLOAD_TIMEOUT {
                    return Err(DomainError::BadRequest(format!(
                        "Download passou de {:.0}s",
                        DOWNLOAD_TIMEOUT.as_secs_f64()
                    )));
                }
            }
            file.sync_all()
                .map_err(|e| DomainError::Io(e.to_string()))?;
            stats.download_bytes = Some(total);
            stats.download_secs = Some(started.elapsed().as_secs_f64().max(0.001));
            if total < 4 {
                return Err(DomainError::BadRequest(
                    "Download não é um .zip válido".into(),
                ));
            }
            completed = true;
            break;
        }
        if !completed {
            return Err(DomainError::BadRequest("Redirects demais".into()));
        }
        let file = File::open(&tmp_path).map_err(|e| DomainError::Io(e.to_string()))?;
        zip::ZipArchive::new(file)
            .map_err(|_| DomainError::BadRequest("Download não é um .zip válido".into()))?;
        Ok(DownloadedZip {
            path: tmp_path,
            _tempdir: tempdir,
            stats,
        })
    }

    fn restore_after_failure(target: &Path, backup: &Option<String>, old_swap: &Option<PathBuf>) {
        let _ = remove_path(target);
        let restore = backup
            .as_ref()
            .map(PathBuf::from)
            .or_else(|| old_swap.clone());
        if let Some(restore) = restore {
            let _ = move_atomic(&restore, target);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn commit_directory_update(
        &self,
        base: &Path,
        name: &str,
        root: &Path,
        make_backup: bool,
        remote_sha: &str,
        old_bytes: Option<u64>,
        new_bytes: u64,
    ) -> Result<(Option<String>, PathBuf), DomainError> {
        let target = confine(base, name)?;
        let mut backup: Option<String> = None;
        let mut old_swap: Option<PathBuf> = None;
        if fs::symlink_metadata(&target).is_ok() {
            if make_backup {
                let bkp = unique_backup(base, name, "")?;
                write_journal(
                    base,
                    name,
                    &json!({"name": name, "zip_only": false, "backup": bkp.to_string_lossy(), "phase": "prepared"}),
                )?;
                move_atomic(&target, &bkp)?;
                backup = Some(bkp.to_string_lossy().to_string());
            } else {
                let swap = unique_swap_path(base, name, "")?;
                write_journal(
                    base,
                    name,
                    &json!({"name": name, "zip_only": false, "backup": swap.to_string_lossy(), "phase": "prepared"}),
                )?;
                move_atomic(&target, &swap)?;
                old_swap = Some(swap);
            }
        }
        if let Err(err) = move_atomic(root, &target) {
            Self::restore_after_failure(&target, &backup, &old_swap);
            return Err(err);
        }
        if backup.is_some() || old_swap.is_some() {
            let journal_backup = backup
                .clone()
                .or_else(|| old_swap.as_ref().map(|p| p.to_string_lossy().to_string()))
                .unwrap_or_default();
            let _ = write_journal(
                base,
                name,
                &json!({"name": name, "zip_only": false, "backup": journal_backup, "phase": "swapped"}),
            );
        }
        let backup_value = backup
            .as_ref()
            .map(|value| Value::String(value.clone()))
            .unwrap_or(Value::Null);
        let state_result = self.state.update_state(base, &mut |state| {
            set_local_sha(state, name, remote_sha, false);
            let entry = state.entry(name.to_string()).or_default();
            entry.insert("dir_backup_path".to_string(), backup_value.clone());
            entry.insert("backup_path".to_string(), backup_value.clone());
            entry.insert("updated_at".to_string(), Value::String(stamp()));
        });
        if let Err(err) = state_result {
            Self::restore_after_failure(&target, &backup, &old_swap);
            return Err(err);
        }
        clear_journal(base, name);
        if backup.is_some() {
            prune_backups(base, name, false);
        }
        if let Some(swap) = &old_swap {
            let _ = remove_path(swap);
        }
        let _ = (old_bytes, new_bytes);
        Ok((backup, target))
    }

    fn replace_zip_locked(
        &self,
        base: &Path,
        name: &str,
        src_zip: &Path,
        make_backup: bool,
        remote_sha: &str,
    ) -> Result<(Option<String>, PathBuf), DomainError> {
        let file = File::open(src_zip)
            .map_err(|_| DomainError::BadRequest("Arquivo baixado não é um .zip válido".into()))?;
        zip::ZipArchive::new(file)
            .map_err(|_| DomainError::BadRequest("Arquivo baixado não é um .zip válido".into()))?;
        let target = confine(base, &format!("{name}.zip"))?;
        let target_meta = fs::symlink_metadata(&target).ok();
        if target_meta
            .as_ref()
            .is_some_and(|meta| meta.file_type().is_symlink())
        {
            return Err(DomainError::BadRequest(format!("{name}.zip é symlink")));
        }
        if target_meta.as_ref().is_some_and(|meta| !meta.is_file()) {
            return Err(DomainError::BadRequest(format!(
                "{name}.zip existe e não é arquivo"
            )));
        }
        let mut backup: Option<String> = None;
        let mut old_swap: Option<PathBuf> = None;
        if target_meta.is_some() {
            if make_backup {
                let bkp = unique_backup(base, name, ".zip")?;
                write_journal(
                    base,
                    name,
                    &json!({"name": name, "zip_only": true, "backup": bkp.to_string_lossy(), "phase": "prepared"}),
                )?;
                move_atomic(&target, &bkp)?;
                backup = Some(bkp.to_string_lossy().to_string());
            } else {
                let swap = unique_swap_path(base, name, ".zip")?;
                write_journal(
                    base,
                    name,
                    &json!({"name": name, "zip_only": true, "backup": swap.to_string_lossy(), "phase": "prepared"}),
                )?;
                move_atomic(&target, &swap)?;
                old_swap = Some(swap);
            }
        }
        if let Err(err) = move_atomic(src_zip, &target) {
            Self::restore_after_failure(&target, &backup, &old_swap);
            return Err(err);
        }
        if backup.is_some() || old_swap.is_some() {
            let journal_backup = backup
                .clone()
                .or_else(|| old_swap.as_ref().map(|p| p.to_string_lossy().to_string()))
                .unwrap_or_default();
            let _ = write_journal(
                base,
                name,
                &json!({"name": name, "zip_only": true, "backup": journal_backup, "phase": "swapped"}),
            );
        }
        let backup_value = backup
            .as_ref()
            .map(|value| Value::String(value.clone()))
            .unwrap_or(Value::Null);
        let state_result = self.state.update_state(base, &mut |state| {
            set_local_sha(state, name, remote_sha, true);
            let entry = state.entry(name.to_string()).or_default();
            entry.insert("zip_backup_path".to_string(), backup_value.clone());
            entry.insert("backup_path".to_string(), backup_value.clone());
            entry.insert("updated_at".to_string(), Value::String(stamp()));
        });
        if let Err(err) = state_result {
            Self::restore_after_failure(&target, &backup, &old_swap);
            return Err(err);
        }
        clear_journal(base, name);
        if backup.is_some() {
            prune_backups(base, name, true);
        }
        if let Some(swap) = &old_swap {
            let _ = remove_path(swap);
        }
        Ok((backup, target))
    }

    fn restore_backup(
        base: &Path,
        name: &str,
        candidates: &[PathBuf],
        zip_only: bool,
    ) -> Result<(String, String, Option<PathBuf>, Vec<PathBuf>), DomainError> {
        let target = if zip_only {
            confine(base, &format!("{name}.zip"))?
        } else {
            confine(base, name)?
        };
        let meta = fs::symlink_metadata(&target).ok();
        if meta.as_ref().is_some_and(|m| m.file_type().is_symlink()) {
            return Err(DomainError::BadRequest(format!(
                "{} é symlink",
                target.file_name().unwrap_or_default().to_string_lossy()
            )));
        }
        if let Some(meta) = &meta
            && ((zip_only && !meta.is_file()) || (!zip_only && !meta.is_dir()))
        {
            return Err(DomainError::BadRequest(format!(
                "{} tem tipo inesperado",
                target.file_name().unwrap_or_default().to_string_lossy()
            )));
        }
        let Some(original) = candidates.last() else {
            return Err(DomainError::BadRequest(format!("Sem backup para {name}")));
        };
        write_journal(
            base,
            name,
            &json!({
                "name": name,
                "zip_only": zip_only,
                "backup": original.to_string_lossy(),
                "phase": "prepared"
            }),
        )?;
        let mut old_target: Option<PathBuf> = None;
        if meta.is_some() {
            let swap = unique_swap_path(base, name, if zip_only { ".zip" } else { "" })?;
            move_atomic(&target, &swap)?;
            old_target = Some(swap);
        }
        if let Err(err) = move_atomic(original, &target) {
            let _ = remove_path(&target);
            if let Some(old) = &old_target {
                let _ = move_atomic(old, &target);
            }
            return Err(err);
        }
        let restored = original.to_string_lossy().to_string();
        let path = target.to_string_lossy().to_string();
        let stale = candidates[..candidates.len() - 1].to_vec();
        Ok((restored, path, old_target, stale))
    }
}

#[async_trait]
impl ArtifactUpdater for FsArtifactUpdater {
    fn recover_pending(
        &self,
        base: &Path,
        name: Option<&str>,
        min_age_seconds: f64,
    ) -> Vec<String> {
        let Ok(meta) = fs::symlink_metadata(base) else {
            return Vec::new();
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Vec::new();
        }
        let mut journals: Vec<PathBuf> = Vec::new();
        if let Some(name) = name {
            let current = journal_path(base, name);
            if fs::symlink_metadata(&current).is_ok() {
                journals.push(current);
            }
            let legacy = base.join(format!(".alldown-journal-{name}.json"));
            if fs::symlink_metadata(&legacy).is_ok() {
                journals.push(legacy);
            }
        } else if let Ok(entries) = fs::read_dir(base) {
            for entry in entries.flatten() {
                let file_name = entry.file_name().to_string_lossy().to_string();
                let is_new =
                    file_name.starts_with(".ghreposync-journal-") && file_name.ends_with(".json");
                let is_old =
                    file_name.starts_with(".alldown-journal-") && file_name.ends_with(".json");
                if is_new || is_old {
                    journals.push(entry.path());
                }
            }
            journals.sort();
        }
        let mut recovered = Vec::new();
        for jp in journals {
            let Ok(meta) = fs::symlink_metadata(&jp) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_file() {
                continue;
            }
            if min_age_seconds > 0.0 {
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                if SystemTime::now()
                    .duration_since(modified)
                    .map(|age| age.as_secs_f64() < min_age_seconds)
                    .unwrap_or(false)
                {
                    continue;
                }
            }
            let Ok(text) = fs::read_to_string(&jp) else {
                continue;
            };
            let Ok(data) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let Some(jname) = data.get("name").and_then(Value::as_str) else {
                continue;
            };
            if validate_name(jname).is_err() {
                continue;
            }
            let zip_only = data
                .get("zip_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let leaf = if zip_only {
                format!("{jname}.zip")
            } else {
                jname.to_string()
            };
            let Ok(target) = confine(base, &leaf) else {
                continue;
            };
            let backup = data.get("backup").and_then(Value::as_str).and_then(|raw| {
                if raw.is_empty() {
                    return None;
                }
                let candidate = PathBuf::from(raw);
                let candidate = if candidate.is_absolute() {
                    candidate
                } else {
                    base.join(candidate)
                };
                is_within(base, &candidate).then_some(candidate)
            });
            if !target.exists() {
                let Some(backup) = &backup else {
                    clear_journal_file(&jp, base);
                    cleanup_old_swaps(base, jname);
                    continue;
                };
                let valid =
                    fs::symlink_metadata(backup).is_ok_and(|meta| !meta.file_type().is_symlink());
                if !valid || move_atomic(backup, &target).is_err() {
                    continue;
                }
                recovered.push(jname.to_string());
            }
            clear_journal_file(&jp, base);
            cleanup_old_swaps(base, jname);
        }
        recovered
    }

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
    ) -> Result<UpdateArtifactResult, DomainError> {
        let _ = (owner, repo, branch);
        validate_name(name)?;
        let _guard = self.lock_for(base, name).await?;
        self.recover_pending(base, Some(name), 0.0);
        let target = confine(base, name)?;
        let meta = fs::symlink_metadata(&target).ok();
        if meta.as_ref().is_some_and(|m| m.file_type().is_symlink()) {
            return Err(DomainError::BadRequest(format!("{name} é symlink")));
        }
        if meta.as_ref().is_some_and(|m| !m.is_dir()) {
            return Err(DomainError::BadRequest(format!(
                "{name} existe e não é pasta"
            )));
        }
        let mut downloaded = self
            .download_zip(zip_url, token, Some(base), Some(name))
            .await?;
        downloaded.stats.remote_sha = Some(remote_sha.to_string());
        let work = tempfile::Builder::new()
            .prefix(&format!(".{name}.ghreposync-"))
            .tempdir_in(base)
            .map_err(|e| DomainError::Io(e.to_string()))?;
        let root = extract_root(&downloaded.path, &work.path().join("extracted"))?;
        let old_bytes = if target.is_dir() {
            Some(dir_bytes(&target))
        } else {
            None
        };
        let new_bytes = dir_bytes(&root);
        let (backup, target) = self.commit_directory_update(
            base,
            name,
            &root,
            make_backup,
            remote_sha,
            old_bytes,
            new_bytes,
        )?;
        Ok(UpdateArtifactResult {
            name: name.to_string(),
            backup,
            path: target.to_string_lossy().to_string(),
            old_bytes,
            new_bytes: Some(new_bytes),
            stats: downloaded.stats.clone(),
        })
    }

    async fn update_zip_only(
        &self,
        base: &Path,
        name: &str,
        zip_url: &str,
        remote_sha: &str,
        token: &str,
        make_backup: bool,
    ) -> Result<UpdateArtifactResult, DomainError> {
        validate_name(name)?;
        let target = confine(base, &format!("{name}.zip"))?;
        let old_bytes = fs::symlink_metadata(&target)
            .ok()
            .filter(|meta| meta.is_file() && !meta.file_type().is_symlink())
            .map(|meta| meta.len());
        let _guard = self.lock_for(base, name).await?;
        self.recover_pending(base, Some(name), 0.0);
        let mut downloaded = self
            .download_zip(zip_url, token, Some(base), Some(name))
            .await?;
        downloaded.stats.remote_sha = Some(remote_sha.to_string());
        let (backup, target) =
            self.replace_zip_locked(base, name, &downloaded.path, make_backup, remote_sha)?;
        let new_bytes = downloaded.stats.download_bytes;
        Ok(UpdateArtifactResult {
            name: name.to_string(),
            backup,
            path: target.to_string_lossy().to_string(),
            old_bytes,
            new_bytes,
            stats: downloaded.stats.clone(),
        })
    }

    async fn rollback_one(
        &self,
        base: &Path,
        name: &str,
        zip_only: Option<bool>,
    ) -> Result<RollbackResult, DomainError> {
        validate_name(name)?;
        let _guard = self.lock_for(base, name).await?;
        self.recover_pending(base, Some(name), 0.0);
        let modes = match zip_only {
            Some(mode) => [mode, !mode],
            None => [false, true],
        };
        let mut candidates: Vec<PathBuf> = Vec::new();
        let mut selected_mode = false;
        for mode in modes {
            let found = list_backups(base, name, mode);
            if !found.is_empty() {
                candidates = found;
                selected_mode = mode;
                break;
            }
        }
        if candidates.is_empty() {
            return Err(DomainError::BadRequest(format!("Sem backup para {name}")));
        }
        let zip_mode = selected_mode;
        let (restored, path, old_target, stale) =
            Self::restore_backup(base, name, &candidates, zip_mode)?;
        let state_result = self.state.update_state(base, &mut |state| {
            let entry = state.entry(name.to_string()).or_default();
            entry.remove(if zip_mode { "zip_sha" } else { "dir_sha" });
            entry.remove("local_sha");
            entry.remove(if zip_mode {
                "zip_backup_path"
            } else {
                "dir_backup_path"
            });
            entry.remove("backup_path");
            entry.insert("rolled_back_at".to_string(), Value::String(stamp()));
        });
        if let Err(err) = state_result {
            let _ = move_atomic(Path::new(&path), Path::new(&restored));
            if let Some(old) = &old_target {
                let _ = move_atomic(old, Path::new(&path));
            }
            clear_journal(base, name);
            return Err(err);
        }
        if let Some(old) = &old_target {
            let _ = remove_path(old);
        }
        for backup in &stale {
            let _ = remove_path(backup);
        }
        clear_journal(base, name);
        Ok(RollbackResult {
            name: name.to_string(),
            restored_from: restored,
            path,
            zip_only: zip_mode,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::FsStateStore;
    use repodeck_domain::models::local_sha_for;

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let file = File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, content) in files {
            zip.start_file(*name, options).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[tokio::test]
    async fn extract_root_zip_slip_and_limits() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.zip");
        make_zip(&good, &[("repo-abc/README.md", "novo")]);
        let dest = dir.path().join("out");
        let root = extract_root(&good, &dest).unwrap();
        assert!(root.ends_with("repo-abc"));
        assert_eq!(fs::read_to_string(root.join("README.md")).unwrap(), "novo");

        let evil = dir.path().join("evil.zip");
        make_zip(&evil, &[("../escape.txt", "x")]);
        let err = extract_root(&evil, &dir.path().join("out2")).unwrap_err();
        assert!(err.to_string().contains("path traversal"));
    }

    #[tokio::test]
    async fn replace_zip_backup_and_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        fs::write(base.join("repo.zip"), b"zip antigo").unwrap();
        let store = Arc::new(FsStateStore::new());
        let progress = Arc::new(ProgressBus::new());
        let updater = FsArtifactUpdater::new(store.clone(), progress);
        let new_zip = base.join("src-new.zip");
        make_zip(&new_zip, &[("repo-new/README.md", "novo")]);
        let guard = updater.lock_for(base, "repo").await.unwrap();
        let (backup, target) = updater
            .replace_zip_locked(base, "repo", &new_zip, true, "sha-new")
            .unwrap();
        drop(guard);
        assert!(backup.is_some());
        assert!(target.is_file());
        let state = store.load_state(base);
        assert_eq!(
            local_sha_for(&state, "repo", true, false, true).as_deref(),
            Some("sha-new")
        );
        let backups = list_backups(base, "repo", true);
        assert_eq!(backups.len(), 1);
        let result = updater
            .rollback_one(base, "repo", Some(true))
            .await
            .unwrap();
        assert!(result.zip_only);
        assert_eq!(fs::read(base.join("repo.zip")).unwrap(), b"zip antigo");
        let state = store.load_state(base);
        assert_eq!(local_sha_for(&state, "repo", true, false, true), None);
    }

    #[tokio::test]
    async fn directory_update_backup_and_rollback_falls_back_mode() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        fs::create_dir_all(base.join("repo")).unwrap();
        fs::write(base.join("repo/old.txt"), "old").unwrap();
        let store = Arc::new(FsStateStore::new());
        let progress = Arc::new(ProgressBus::new());
        let updater = FsArtifactUpdater::new(store.clone(), progress);
        let root = base.join("root-new");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("new.txt"), "new").unwrap();
        let guard = updater.lock_for(base, "repo").await.unwrap();
        let (backup, target) = updater
            .commit_directory_update(base, "repo", &root, true, "sha-dir", Some(3), 3)
            .unwrap();
        drop(guard);
        assert!(backup.is_some());
        assert_eq!(target, base.join("repo"));
        assert_eq!(
            fs::read_to_string(base.join("repo/new.txt")).unwrap(),
            "new"
        );
        let state = store.load_state(base);
        assert_eq!(
            local_sha_for(&state, "repo", false, false, true).as_deref(),
            Some("sha-dir")
        );
        // rollback preferindo zip_only=true não acha backup zip e cai para pasta
        let result = updater
            .rollback_one(base, "repo", Some(true))
            .await
            .unwrap();
        assert!(!result.zip_only);
        assert!(base.join("repo/old.txt").exists());
    }

    #[test]
    fn confine_rejeita_symlink_mesmo_dentro_da_base() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        fs::create_dir_all(base.join(".ghreposync")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(base.join(".ghreposync"), base.join("repo")).unwrap();
        #[cfg(unix)]
        assert!(confine(base, "repo").is_err());
    }

    #[test]
    fn recover_pending_mantem_journal_quando_backup_invalido() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let missing = base.join(".repo.ghreposync-old-inexistente");
        let store = Arc::new(FsStateStore::new());
        let updater = FsArtifactUpdater::new(store, Arc::new(ProgressBus::new()));
        write_journal(
            base,
            "repo",
            &json!({"name": "repo", "zip_only": false, "backup": missing.to_string_lossy(), "phase": "prepared"}),
        )
        .unwrap();
        assert!(updater.recover_pending(base, None, 0.0).is_empty());
        assert!(journal_path(base, "repo").exists());
    }

    #[tokio::test]
    async fn rollback_restaura_backup_mais_antigo_e_poda_meio() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        for (name, content) in [
            ("repo.bak-20260101-000001", "v0"),
            ("repo.bak-20260102-000001", "v1"),
            ("repo.bak-20260103-000001", "v2"),
        ] {
            fs::create_dir_all(base.join(name)).unwrap();
            fs::write(base.join(name).join("state.txt"), content).unwrap();
        }
        fs::create_dir_all(base.join("repo")).unwrap();
        fs::write(base.join("repo/state.txt"), "atual").unwrap();
        let store = Arc::new(FsStateStore::new());
        let updater = FsArtifactUpdater::new(store, Arc::new(ProgressBus::new()));
        updater
            .rollback_one(base, "repo", Some(false))
            .await
            .unwrap();
        assert_eq!(
            fs::read_to_string(base.join("repo/state.txt")).unwrap(),
            "v0"
        );
        assert!(list_backups(base, "repo", false).is_empty());
        assert!(!journal_path(base, "repo").exists());

        for stamp in [
            "20260101-000001",
            "20260102-000001",
            "20260103-000001",
            "20260104-000001",
        ] {
            fs::create_dir_all(base.join(format!("keep.bak-{stamp}"))).unwrap();
        }
        prune_backups(base, "keep", false);
        let left: Vec<String> = list_backups(base, "keep", false)
            .into_iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(
            left,
            vec![
                "keep.bak-20260104-000001".to_string(),
                "keep.bak-20260101-000001".to_string()
            ]
        );
    }

    #[test]
    fn recover_pending_restores_backup() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let backup = base.join(".repo.ghreposync-old-20260101-000000-000000-aaaaaaaa");
        fs::create_dir_all(&backup).unwrap();
        fs::write(backup.join("old.txt"), "old").unwrap();
        let store = Arc::new(FsStateStore::new());
        let progress = Arc::new(ProgressBus::new());
        let updater = FsArtifactUpdater::new(store, progress);
        write_journal(
            base,
            "repo",
            &json!({"name": "repo", "zip_only": false, "backup": backup.to_string_lossy(), "phase": "prepared"}),
        )
        .unwrap();
        let recovered = updater.recover_pending(base, None, 0.0);
        assert_eq!(recovered, vec!["repo"]);
        assert!(base.join("repo/old.txt").exists());
        assert!(!journal_path(base, "repo").exists());
        assert!(!backup.exists());
    }

    #[test]
    fn security_checks_zip_entry_and_private_ip() {
        assert!(validate_zip_entry("a/b.txt").is_ok());
        assert!(validate_zip_entry("../x").is_err());
        assert!(validate_zip_entry("/abs").is_err());
        assert!(validate_zip_entry("C:\\x").is_err());
        assert!(!is_public_ip("127.0.0.1".parse().unwrap()));
        assert!(!is_public_ip("10.0.0.1".parse().unwrap()));
        assert!(is_public_ip("8.8.8.8".parse().unwrap()));
    }
}
