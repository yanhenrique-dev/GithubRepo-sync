use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use repodeck_application::ports::{Discovery, StateStore};
use repodeck_domain::errors::DomainError;
use repodeck_domain::models::ScannedItem;
use repodeck_domain::validation::{
    is_backup_name, name_to_github, parse_github_url, strip_branch_suffix, validate_name,
};

use crate::zipmeta::{explain_dir, explain_zip};

pub const MAX_SCAN_ENTRIES: usize = 5000;

pub struct FsDiscovery {
    state: Arc<dyn StateStore>,
}

impl FsDiscovery {
    pub fn new(state: Arc<dyn StateStore>) -> Self {
        Self { state }
    }
}

impl Discovery for FsDiscovery {
    fn scan_base(&self, base: &Path) -> Result<Vec<ScannedItem>, DomainError> {
        if !base.is_dir() {
            return Ok(Vec::new());
        }
        let mapping = self.state.load_mapping(base);
        let entries: Vec<_> = std::fs::read_dir(base)
            .map_err(|_| {
                DomainError::ScanInvalid(format!("pasta não pode ser lida: {}", base.display()))
            })?
            .flatten()
            .collect();
        if entries.len() > MAX_SCAN_ENTRIES {
            return Err(DomainError::ScanInvalid(format!(
                "pasta tem entradas demais (limite {MAX_SCAN_ENTRIES})"
            )));
        }
        let mut dirs: HashMap<String, PathBuf> = HashMap::new();
        let mut zips: HashMap<String, PathBuf> = HashMap::new();
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || is_backup_name(&name) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                dirs.insert(name, path);
            } else if meta.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
            {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                zips.insert(stem, path);
            }
        }
        let mut names: BTreeSet<String> = BTreeSet::new();
        names.extend(dirs.keys().cloned());
        names.extend(zips.keys().cloned());
        for name in mapping.keys() {
            if validate_name(name).is_ok() && !is_backup_name(name) {
                names.insert(name.clone());
            }
        }
        if names.len() > MAX_SCAN_ENTRIES {
            return Err(DomainError::ScanInvalid(format!(
                "pasta tem itens demais (limite {MAX_SCAN_ENTRIES})"
            )));
        }

        let mut items = Vec::with_capacity(names.len());
        for name in names {
            let entry = mapping.get(&name);
            let mut url = entry
                .map(|entry| entry.url.clone())
                .filter(|value| !value.is_empty());
            let branch = entry
                .and_then(|entry| entry.branch.clone())
                .filter(|branch| !branch.is_empty())
                .unwrap_or_else(|| "main".to_string());
            let branch_explicit = entry
                .and_then(|entry| entry.branch_explicit)
                .unwrap_or(branch != "main");
            let mut auto = false;

            let mut owner_repo = url.as_deref().and_then(parse_github_url);
            if owner_repo.is_none() {
                owner_repo = name_to_github(&name);
                if let Some((owner, repo)) = &owner_repo
                    && url.is_none()
                {
                    url = Some(format!("https://github.com/{owner}/{repo}"));
                }
            }
            let mut tried: Vec<String> = Vec::new();
            if owner_repo.is_none() && (zips.contains_key(&name) || dirs.contains_key(&name)) {
                if let Some(zip_path) = zips.get(&name) {
                    let (hit, notes) = explain_zip(zip_path);
                    tried.extend(notes);
                    if let Some((owner, repo)) = hit {
                        url = Some(format!("https://github.com/{owner}/{repo}"));
                        owner_repo = Some((owner, repo));
                        auto = true;
                    }
                }
                if owner_repo.is_none()
                    && let Some(dir_path) = dirs.get(&name)
                {
                    let (hit, notes) = explain_dir(dir_path);
                    for note in notes {
                        if !tried.contains(&note) {
                            tried.push(note);
                        }
                    }
                    if let Some((owner, repo)) = hit {
                        url = Some(format!("https://github.com/{owner}/{repo}"));
                        owner_repo = Some((owner, repo));
                        auto = true;
                    }
                }
            }

            let guess = strip_branch_suffix(&name);
            let unmapped_tried = if owner_repo.is_none() && !tried.is_empty() {
                Some(tried.iter().take(5).cloned().collect::<Vec<_>>())
            } else {
                None
            };
            items.push(ScannedItem {
                name: name.clone(),
                local_dir: dirs.get(&name).map(|p| p.to_string_lossy().to_string()),
                zip_path: zips.get(&name).map(|p| p.to_string_lossy().to_string()),
                github_url: url,
                branch,
                branch_explicit,
                mapped: owner_repo.is_some(),
                auto,
                owner: owner_repo.as_ref().map(|pair| pair.0.clone()),
                repo: owner_repo.as_ref().map(|pair| pair.1.clone()),
                suggested_repo: if owner_repo.is_none() && guess != name {
                    Some(guess)
                } else {
                    None
                },
                tried: unmapped_tried,
                local_sha: None,
                can_rollback: false,
                last_check: None,
            });
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::FsStateStore;
    use std::io::Write;

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, content) in files {
            zip.start_file(*name, options).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn scan_dirs_zips_mapping_and_ignores_generated() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("octo__hello")).unwrap();
        make_zip(
            &dir.path().join("world-main.zip"),
            &[(
                "world-main/package.json",
                r#"{"repository":{"url":"https://github.com/acme/world"}}"#,
            )],
        );
        std::fs::create_dir_all(dir.path().join("custom")).unwrap();
        std::fs::write(
            dir.path().join("repos.json"),
            r#"{"custom":{"url":"https://github.com/manual/map","branch":"dev"}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("lonely")).unwrap();
        std::fs::create_dir_all(dir.path().join(".ghreposync")).unwrap();
        std::fs::create_dir_all(dir.path().join("repo.bak-20260101-000001")).unwrap();
        std::fs::write(dir.path().join("repo.zip.bak-20260101-000001"), b"x").unwrap();

        let store = Arc::new(FsStateStore::new());
        let discovery = FsDiscovery::new(store);
        let items: HashMap<_, _> = discovery
            .scan_base(dir.path())
            .unwrap()
            .into_iter()
            .map(|item| (item.name.clone(), item))
            .collect();
        assert!(!items.contains_key(".ghreposync"));
        assert!(!items.contains_key("repo.bak-20260101-000001"));
        assert!(items["octo__hello"].mapped);
        assert_eq!(items["octo__hello"].owner.as_deref(), Some("octo"));
        assert!(items["world-main"].mapped);
        assert!(items["world-main"].auto);
        assert_eq!(items["custom"].branch, "dev");
        assert!(items["custom"].branch_explicit);
        assert!(!items["lonely"].mapped);
        assert_eq!(items["lonely"].suggested_repo, None);
        assert_eq!(items["lonely"].tried.as_ref().unwrap().len(), 1);
    }

    #[test]
    fn scan_mapping_only_and_empty() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("repos.json"),
            r#"{"ghost":{"url":"https://github.com/a/b"}}"#,
        )
        .unwrap();
        let store = Arc::new(FsStateStore::new());
        let discovery = FsDiscovery::new(store);
        let items = discovery.scan_base(dir.path()).unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].mapped);
        assert_eq!(items[0].local_dir, None);
        assert_eq!(items[0].branch, "main");
        assert!(!items[0].branch_explicit);
    }
}
