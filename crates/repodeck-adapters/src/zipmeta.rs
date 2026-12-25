use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

const CANDIDATES: &[&str] = &[
    "package.json",
    "composer.json",
    "pyproject.toml",
    "cargo.toml",
    "go.mod",
    "setup.py",
    "setup.cfg",
    "citation.cff",
    "readme.md",
];
const METADATA_READ_LIMIT: u64 = 64 * 1024;
const MAX_METADATA_ENTRIES: usize = 50_000;
const MAX_METADATA_FILES: usize = 10_000;
const MAX_METADATA_TOTAL_UNCOMPRESSED: u64 = 512 * 1024 * 1024;
const OWNER_BLACKLIST: &[&str] = &[
    "user-attachments",
    "actions",
    "apps",
    "settings",
    "marketplace",
    "orgs",
    "topics",
    "search",
    "site",
    "login",
    "join",
    "new",
    "features",
    "about",
];
const JUNK: &[&str] = &["design.md", "readme.md", "license.md"];

static GH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?:^|[^A-Za-z0-9.-])(?:www\.)?github\.com/([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+?)(?:\.git)?(?:[/#?\s"'\]\)>,;!]|$)"#,
    )
    .unwrap()
});

fn key_for(filename: &str) -> Option<&'static str> {
    let base = filename.rsplit('/').next()?.to_ascii_lowercase();
    if let Some(found) = CANDIDATES.iter().find(|candidate| **candidate == base) {
        return Some(found);
    }
    if base.starts_with("readme") {
        return Some("readme.md");
    }
    None
}

fn github_links(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let blacklist: HashSet<&str> = OWNER_BLACKLIST.iter().copied().collect();
    for caps in GH_RE.captures_iter(text) {
        let owner = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let raw_repo = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let repo = raw_repo
            .strip_suffix(".git")
            .unwrap_or(raw_repo)
            .trim_end_matches('/')
            .trim_end_matches('.');
        if owner.is_empty() || repo.is_empty() {
            continue;
        }
        if JUNK.contains(&repo.to_ascii_lowercase().as_str()) {
            continue;
        }
        if blacklist.contains(owner.to_ascii_lowercase().as_str()) {
            continue;
        }
        out.push((owner.to_string(), repo.to_string()));
    }
    out
}

fn from_text(text: &str) -> Option<(String, String)> {
    github_links(text).into_iter().next()
}

fn from_readme(text: &str, repo_guess: &str) -> Option<(String, String)> {
    let mut first: Option<(String, String)> = None;
    for (owner, repo) in github_links(text) {
        if first.is_none() {
            first = Some((owner.clone(), repo.clone()));
        }
        if repo.eq_ignore_ascii_case(repo_guess) {
            return Some((owner, repo));
        }
    }
    first
}

fn from_package_json(text: &str) -> Option<(String, String)> {
    let Ok(data) = serde_json::from_str::<Value>(text) else {
        return from_text(text);
    };
    let obj = data.as_object()?;
    let repo_field = match obj.get("repository") {
        Some(Value::Object(map)) => map.get("url").and_then(Value::as_str).unwrap_or(""),
        Some(Value::String(s)) => s.as_str(),
        _ => "",
    };
    if let Some(hit) = from_text(repo_field) {
        return Some(hit);
    }
    if let Some(homepage) = obj.get("homepage").and_then(Value::as_str)
        && let Some(hit) = from_text(homepage)
    {
        return Some(hit);
    }
    from_text(text)
}

fn hit_from_file(kind: &str, text: &str, guess: &str) -> Option<(String, String)> {
    match kind {
        "package.json" => from_package_json(text),
        "readme.md" => from_readme(text, guess),
        _ => from_text(text),
    }
}

fn read_prefix<R: Read>(reader: R) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    reader.take(METADATA_READ_LIMIT).read_to_end(&mut buf)?;
    Ok(buf)
}

/// Igual a explain_zip: devolve (owner/repo ou None, notas do que foi vasculhado).
pub fn explain_zip(zip_path: &Path) -> (Option<(String, String)>, Vec<String>) {
    let guess = repodeck_domain::validation::strip_branch_suffix(
        zip_path.file_stem().and_then(|s| s.to_str()).unwrap_or(""),
    );
    let mut notes = Vec::new();
    let file = match File::open(zip_path) {
        Ok(file) => file,
        Err(_) => return (None, vec!["zip ilegível".into()]),
    };
    let mut archive = match zip::ZipArchive::new(file) {
        Ok(archive) => archive,
        Err(_) => return (None, vec!["zip ilegível".into()]),
    };
    let mut entries: Vec<(usize, String, u64, bool)> = Vec::new();
    for index in 0..archive.len() {
        let Ok(entry) = archive.by_index(index) else {
            return (None, vec!["zip ilegível".into()]);
        };
        entries.push((
            index,
            entry.name().to_string(),
            entry.size(),
            entry.is_dir(),
        ));
    }
    if entries.len() > MAX_METADATA_ENTRIES {
        return (None, vec!["zip com entradas demais".into()]);
    }
    let total_uncompressed = entries
        .iter()
        .try_fold(0u64, |acc, entry| acc.checked_add(entry.2));
    if total_uncompressed.is_none_or(|total| total > MAX_METADATA_TOTAL_UNCOMPRESSED) {
        return (None, vec!["zip grande demais".into()]);
    }
    let files: Vec<_> = entries.into_iter().filter(|entry| !entry.3).collect();
    if files.is_empty() {
        return (None, vec!["zip vazio".into()]);
    }
    let mut shallowest: HashMap<&'static str, (usize, String)> = HashMap::new();
    for (index, name, _size, _is_dir) in &files {
        let Some(key) = key_for(name) else {
            continue;
        };
        let depth = name.matches('/').count();
        let replace = match shallowest.get(key) {
            None => true,
            Some((_, previous)) => depth < previous.matches('/').count(),
        };
        if replace {
            shallowest.insert(key, (*index, name.clone()));
        }
    }
    if shallowest.is_empty() {
        return (None, vec!["sem package.json/README no zip".into()]);
    }
    for wanted in CANDIDATES {
        let Some((index, _name)) = shallowest.get(wanted) else {
            continue;
        };
        let raw = match archive.by_index(*index) {
            Ok(entry) => match read_prefix(entry) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(_) => {
                    notes.push(format!("{wanted}: ilegível"));
                    continue;
                }
            },
            Err(_) => {
                notes.push(format!("{wanted}: ilegível"));
                continue;
            }
        };
        if let Some(hit) = hit_from_file(wanted, &raw, &guess) {
            return (Some(hit), notes);
        }
        notes.push(format!("{wanted}: sem url"));
    }
    (None, notes)
}

pub fn inspect_zip(zip_path: &Path) -> Option<(String, String)> {
    explain_zip(zip_path).0
}

pub fn explain_dir(dir_path: &Path) -> (Option<(String, String)>, Vec<String>) {
    let guess = repodeck_domain::validation::strip_branch_suffix(
        dir_path.file_name().and_then(|s| s.to_str()).unwrap_or(""),
    );
    let mut notes = Vec::new();
    let entries = match std::fs::read_dir(dir_path) {
        Ok(entries) => entries,
        Err(_) => return (None, vec!["pasta ilegível".into()]),
    };
    let mut all = Vec::new();
    for entry in entries.flatten() {
        all.push(entry);
    }
    if all.len() > MAX_METADATA_FILES {
        return (None, vec!["pasta com arquivos demais".into()]);
    }
    let mut children: HashMap<String, std::path::PathBuf> = HashMap::new();
    for entry in all {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() || meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        children.insert(name, path);
    }
    let mut order: Vec<&str> = CANDIDATES
        .iter()
        .copied()
        .filter(|c| *c != "readme.md")
        .collect();
    if children.keys().any(|name| name.starts_with("readme")) {
        order.push("readme.md");
    }
    for wanted in order {
        let fp = if wanted == "readme.md" {
            children
                .iter()
                .find(|(name, _)| name.starts_with("readme"))
                .map(|(_, path)| path.clone())
        } else {
            children.get(wanted).cloned()
        };
        let Some(fp) = fp else {
            continue;
        };
        let raw = match File::open(&fp).and_then(read_prefix) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(_) => {
                notes.push(format!("{wanted}: ilegível"));
                continue;
            }
        };
        if let Some(hit) = hit_from_file(wanted, &raw, &guess) {
            return (Some(hit), notes);
        }
        notes.push(format!("{wanted}: sem url"));
    }
    if notes.is_empty() {
        return (None, vec!["sem package.json/README na pasta".into()]);
    }
    (None, notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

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

    #[test]
    fn inspect_zip_package_json_dict_and_homepage() {
        let dir = tempfile::tempdir().unwrap();
        let z1 = dir.path().join("repo-main.zip");
        make_zip(
            &z1,
            &[(
                "repo-main/package.json",
                r#"{"repository":{"url":"https://github.com/acme/widget.git"}}"#,
            )],
        );
        assert_eq!(inspect_zip(&z1), Some(("acme".into(), "widget".into())));
        let z2 = dir.path().join("x-master.zip");
        make_zip(
            &z2,
            &[(
                "x-master/package.json",
                r#"{"homepage":"https://github.com/foo/bar"}"#,
            )],
        );
        assert_eq!(inspect_zip(&z2), Some(("foo".into(), "bar".into())));
    }

    #[test]
    fn inspect_zip_pyproject_and_readme_preference() {
        let dir = tempfile::tempdir().unwrap();
        let z = dir.path().join("project-dev.zip");
        make_zip(
            &z,
            &[
                (
                    "project-dev/pyproject.toml",
                    "url = 'https://github.com/o/project'",
                ),
                (
                    "project-dev/README.md",
                    "badge https://github.com/tool/badge e https://github.com/me/project",
                ),
            ],
        );
        assert_eq!(explain_zip(&z).0, Some(("o".into(), "project".into())));
    }

    #[test]
    fn explain_dir_reads_folder_and_readme_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("myrepo-main");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(
            repo.join("README.md"),
            "https://github.com/someone/else e https://github.com/acme/myrepo",
        )
        .unwrap();
        assert_eq!(explain_dir(&repo).0, Some(("acme".into(), "myrepo".into())));
    }

    #[test]
    fn github_links_rejeita_subdominios_e_dominios_falsos() {
        assert_eq!(
            from_text("https://www.github.com/octo/hello"),
            Some(("octo".into(), "hello".into()))
        );
        assert_eq!(from_text("https://api.github.com/repos/octo/hello"), None);
        assert_eq!(from_text("https://gist.github.com/octo/abc"), None);
        assert_eq!(from_text("https://notgithub.com/octo/hello"), None);
        assert_eq!(from_text("https://github.com.evil.com/octo/hello"), None);
    }

    #[test]
    fn empty_or_broken_zip_returns_notes() {
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("e.zip");
        make_zip(&empty, &[]);
        let (hit, notes) = explain_zip(&empty);
        assert!(hit.is_none());
        assert!(notes.contains(&"zip vazio".to_string()));
        let broken = dir.path().join("broken.zip");
        std::fs::write(&broken, b"not a zip").unwrap();
        assert_eq!(explain_zip(&broken).1, vec!["zip ilegível"]);
    }
}
