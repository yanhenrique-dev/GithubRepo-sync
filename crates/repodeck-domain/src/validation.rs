use std::sync::LazyLock;

use regex::Regex;
use url::Url;

use crate::errors::DomainError;

const OWNER_REPO_PATTERN: &str = r"^[A-Za-z0-9_.-]+$";
const BRANCH_PATTERN: &str = r"^[A-Za-z0-9_./-]+$";
const NAME_PATTERN: &str = r"^[A-Za-z0-9_.-]+$";

static OWNER_REPO_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(OWNER_REPO_PATTERN).unwrap());
static BRANCH_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(BRANCH_PATTERN).unwrap());
static NAME_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(NAME_PATTERN).unwrap());
static BRANCH_SUFFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-(main|master|develop|development|dev|stable|latest)$").unwrap());
static BACKUP_SUFFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.bak-\d{8}-\d{6}(?:-\d{6})?(?:-[0-9a-f]{6,8})?$").unwrap());

pub fn validate_owner_repo(value: &str, what: &str) -> Result<(), DomainError> {
    if value.is_empty() || !OWNER_REPO_RE.is_match(value) || matches!(value, "." | "..") {
        return Err(DomainError::BadRequest(format!(
            "{what} inválido: {value:?}"
        )));
    }
    Ok(())
}

pub fn validate_branch(branch: &str) -> Result<(), DomainError> {
    let bad = branch.is_empty()
        || branch.len() > 255
        || !BRANCH_RE.is_match(branch)
        || matches!(branch, "." | "..")
        || branch.starts_with('/')
        || branch.ends_with('/')
        || branch.ends_with(".lock")
        || branch.contains("//")
        || branch.split('/').any(|part| part == "..")
        || branch
            .chars()
            .any(|c| matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\'));
    if bad {
        return Err(DomainError::BadRequest(format!(
            "branch inválido: {branch:?}"
        )));
    }
    Ok(())
}

/// Nome de repo local seguro: sem `/`, `..`, `*` ou absoluto.
pub fn validate_name(name: &str) -> Result<(), DomainError> {
    if name.is_empty() || !NAME_RE.is_match(name) || matches!(name, "." | "..") {
        return Err(DomainError::BadRequest(format!("nome inválido: {name:?}")));
    }
    Ok(())
}

/// Branch pode conter `/` válido; quote para não virar path na URL da API.
pub fn quote_branch(branch: &str) -> Result<String, DomainError> {
    validate_branch(branch)?;
    Ok(
        percent_encoding::utf8_percent_encode(branch, percent_encoding::NON_ALPHANUMERIC)
            .to_string(),
    )
}

/// Mesmo parser estrito da v1: só github.com/www.github.com, sem credenciais,
/// porta custom ou segmentos `.`/`..`.
pub fn parse_github_url(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let input = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let url = Url::parse(&input).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    if host != "github.com" && host != "www.github.com" {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    if url.port().is_some() && url.port() != Some(443) {
        return None;
    }
    let segments: Vec<&str> = url
        .path()
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if segments.len() < 2 {
        return None;
    }
    let owner = segments[0];
    let repo = segments[1].strip_suffix(".git").unwrap_or(segments[1]);
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    if matches!(owner, "." | "..") || matches!(repo, "." | "..") {
        return None;
    }
    if !OWNER_REPO_RE.is_match(owner) || !OWNER_REPO_RE.is_match(repo) {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

pub fn name_to_github(name: &str) -> Option<(String, String)> {
    let (owner, repo) = name.split_once("__")?;
    if !OWNER_REPO_RE.is_match(owner) || !OWNER_REPO_RE.is_match(repo) {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

pub fn strip_branch_suffix(name: &str) -> String {
    BRANCH_SUFFIX_RE.replace(name, "").into_owned()
}

pub fn is_backup_name(name: &str) -> bool {
    BACKUP_SUFFIX_RE.is_match(name)
}

/// Backup gerado pelo app: `<stem>.bak-YYYYMMDD-HHMMSS[-micro][-uuid]`.
pub fn is_generated_backup_name(name: &str, repo_name: &str, zip_only: bool) -> bool {
    let stem = if zip_only {
        format!("{repo_name}.zip")
    } else {
        repo_name.to_string()
    };
    let pattern = format!(
        r"^{}\.bak-(?:\d{{8}}-\d{{6}}(?:-\d{{6}})?(?:-[0-9a-f]{{6,8}})?)$",
        regex::escape(&stem)
    );
    Regex::new(&pattern)
        .map(|re| re.is_match(name))
        .unwrap_or(false)
}

/// Valida host HTTPS de download (parte sem DNS; DNS/redirect ficam no adapter).
pub fn validate_https_download_url(raw: &str, what: &str) -> Result<String, DomainError> {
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
    Ok(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_github_url_variants() {
        assert_eq!(
            parse_github_url("https://github.com/octo/hello"),
            Some(("octo".into(), "hello".into()))
        );
        assert_eq!(
            parse_github_url("https://github.com/octo/hello.git/"),
            Some(("octo".into(), "hello".into()))
        );
        assert_eq!(parse_github_url("https://gitlab.com/octo/hello"), None);
        assert_eq!(parse_github_url("https://github.com/octo"), None);
        assert_eq!(parse_github_url("https://github.com//repo"), None);
        assert_eq!(parse_github_url("https://github.com.evil.com/o/r"), None);
        assert_eq!(parse_github_url("https://user:pass@github.com/o/r"), None);
    }

    #[test]
    fn name_convention_and_suffix() {
        assert_eq!(
            name_to_github("octo__hello"),
            Some(("octo".into(), "hello".into()))
        );
        assert_eq!(name_to_github("plain"), None);
        assert_eq!(strip_branch_suffix("repo-main"), "repo");
        assert_eq!(strip_branch_suffix("repo-dev"), "repo");
        assert_eq!(strip_branch_suffix("repo"), "repo");
    }

    #[test]
    fn branch_validation_matches_v1() {
        assert!(validate_branch("main").is_ok());
        assert!(validate_branch("feature/x").is_ok());
        assert!(validate_branch("").is_err());
        assert!(validate_branch("../x").is_err());
        assert!(validate_branch("a.lock").is_err());
        assert!(validate_branch("a//b").is_err());
        assert!(quote_branch("feature/x").unwrap().contains("%2F"));
    }

    #[test]
    fn names_and_backups() {
        assert!(validate_name("repo").is_ok());
        assert!(validate_name("../repo").is_err());
        assert!(is_generated_backup_name(
            "repo.bak-20260101-000001",
            "repo",
            false
        ));
        assert!(is_generated_backup_name(
            "repo.zip.bak-20260101-000001-abcdef12",
            "repo",
            true
        ));
        assert!(!is_generated_backup_name("api.bak-tools", "api", false));
    }
}
