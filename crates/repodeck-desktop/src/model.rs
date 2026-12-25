use std::collections::HashMap;

use repodeck_domain::models::{CheckedItem, ScannedItem, TokenStatus};

use crate::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Behind,
    Ready,
}

impl Filter {
    pub fn label(self) -> String {
        match self {
            Self::All => tr("app.filter.all"),
            Self::Behind => tr("app.filter.behind"),
            Self::Ready => tr("app.filter.ready"),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Behind => "behind",
            Self::Ready => "ready",
        }
    }

    pub fn parse_str(value: &str) -> Self {
        match value {
            "behind" => Self::Behind,
            "ready" => Self::Ready,
            _ => Self::All,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Error,
    Unmapped,
    Behind,
    Ready,
    Pending,
}

impl StatusKind {
    pub fn label(self) -> String {
        match self {
            Self::Error => tr("app.status_kind.error"),
            Self::Unmapped => tr("app.status_kind.unmapped"),
            Self::Behind => tr("app.status_kind.behind"),
            Self::Ready => tr("app.status_kind.ready"),
            Self::Pending => tr("app.status_kind.pending"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub all: usize,
    pub behind: usize,
    pub ready: usize,
    pub errors: usize,
    pub attention: usize,
}

/// Precedência igual à v1: erro > sem dono > behind > em dia > aguardando.
pub fn status_kind(item: &ScannedItem, checked: Option<&CheckedItem>) -> StatusKind {
    if checked.is_some_and(|c| c.error.is_some()) {
        return StatusKind::Error;
    }
    if !item.mapped {
        return StatusKind::Unmapped;
    }
    match checked.and_then(|c| c.behind) {
        Some(true) => StatusKind::Behind,
        Some(false) => StatusKind::Ready,
        None => StatusKind::Pending,
    }
}

pub fn status_detail(item: &ScannedItem, checked: Option<&CheckedItem>) -> String {
    if let Some(error) = checked.and_then(|c| c.error.as_deref()) {
        return error.to_string();
    }
    match status_kind(item, checked) {
        StatusKind::Unmapped => tr("app.status_detail.unmapped"),
        StatusKind::Behind => tr("app.status_detail.behind"),
        StatusKind::Ready => tr("app.status_detail.ready"),
        StatusKind::Pending => tr("app.status_detail.pending"),
        StatusKind::Error => tr("app.status_detail.error"),
    }
}

/// Regra dos atalhos globais E/C (equivalente à v1): opt-out, sem modificador,
/// sem repetição e nunca dentro de campo de texto.
pub fn shortcut_allowed(enabled: bool, key: &str, has_modifier: bool, in_text_input: bool) -> bool {
    enabled
        && !has_modifier
        && !in_text_input
        && matches!(key.to_ascii_lowercase().as_str(), "e" | "c")
}

pub fn is_review_row(item: &ScannedItem, checked: Option<&CheckedItem>) -> bool {
    !item.mapped || checked.is_some_and(|c| c.error.is_some())
}

pub fn compute_counts(items: &[ScannedItem], checked: &HashMap<String, CheckedItem>) -> Counts {
    let mut counts = Counts {
        all: items.len(),
        ..Counts::default()
    };
    for item in items {
        let check = checked.get(&item.name);
        match status_kind(item, check) {
            StatusKind::Error => {
                counts.errors += 1;
                counts.attention += 1;
            }
            StatusKind::Unmapped => {
                counts.attention += 1;
            }
            StatusKind::Behind => counts.behind += 1,
            StatusKind::Ready => counts.ready += 1,
            StatusKind::Pending => {}
        }
    }
    counts
}

fn matches_query(item: &ScannedItem, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let haystack = [
        item.name.as_str(),
        item.owner.as_deref().unwrap_or(""),
        item.repo.as_deref().unwrap_or(""),
        item.github_url.as_deref().unwrap_or(""),
        item.branch.as_str(),
    ]
    .join(" ")
    .to_lowercase();
    haystack.contains(needle)
}

pub fn review_rows(
    items: &[ScannedItem],
    checked: &HashMap<String, CheckedItem>,
    query: &str,
) -> Vec<ScannedItem> {
    let needle = query.trim().to_lowercase();
    items
        .iter()
        .filter(|item| is_review_row(item, checked.get(&item.name)) && matches_query(item, &needle))
        .cloned()
        .collect()
}

pub fn visible_rows(
    items: &[ScannedItem],
    checked: &HashMap<String, CheckedItem>,
    filter: Filter,
    query: &str,
) -> Vec<ScannedItem> {
    let needle = query.trim().to_lowercase();
    items
        .iter()
        .filter(|item| {
            let check = checked.get(&item.name);
            if is_review_row(item, check) {
                return false;
            }
            let filter_ok = match filter {
                Filter::All => true,
                Filter::Behind => status_kind(item, check) == StatusKind::Behind,
                Filter::Ready => status_kind(item, check) == StatusKind::Ready,
            };
            filter_ok && matches_query(item, &needle)
        })
        .cloned()
        .collect()
}

/// Equivalente ao `looksLikePath` da v1: caminho absoluto ou com `~`.
pub fn looks_like_path(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.chars().count() > 1 && (trimmed.starts_with('/') || trimmed.starts_with('~'))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenTone {
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenBadge {
    pub tone: TokenTone,
    pub title_key: &'static str,
    pub detail: String,
}

/// Mesma precedência do badge "GitHub API" da v1 (rate limit > token inválido
/// > conectado > desconhecido > sem token).
pub fn token_badge(status: &TokenStatus) -> TokenBadge {
    if status.rate_limited {
        return TokenBadge {
            tone: TokenTone::Warning,
            title_key: "app.token.rate_limit_title",
            detail: tr("app.token.rate_limit_detail"),
        };
    }
    if status.valid == Some(false) {
        return TokenBadge {
            tone: TokenTone::Error,
            title_key: "app.token.invalid_title",
            detail: tr("app.token.invalid_detail"),
        };
    }
    if status.configured && status.valid == Some(true) {
        let remaining = status
            .remaining
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into());
        let limit = status
            .limit
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into());
        return TokenBadge {
            tone: TokenTone::Success,
            title_key: "app.token.connected_title",
            detail: format!("{remaining}/{limit} requests"),
        };
    }
    if status.configured && status.valid.is_none() {
        return TokenBadge {
            tone: TokenTone::Warning,
            title_key: "app.token.unknown_title",
            detail: tr("app.token.unknown_detail"),
        };
    }
    let detail = match (status.remaining, status.limit) {
        (Some(remaining), Some(limit)) => format!("{remaining}/{limit} requests"),
        _ => tr("app.token.hour_detail"),
    };
    TokenBadge {
        tone: TokenTone::Warning,
        title_key: "app.token.no_token_title",
        detail,
    }
}

/// Rótulo de artefato da v1: pasta, ZIP, ambos ou nenhum.
pub fn artifact_label(item: &ScannedItem) -> String {
    let mut values = Vec::new();
    if item.local_dir.as_deref().is_some_and(|v| !v.is_empty()) {
        values.push(tr("app.artifact.folder"));
    }
    if item.zip_path.as_deref().is_some_and(|v| !v.is_empty()) {
        values.push(tr("app.artifact.zip"));
    }
    if values.is_empty() {
        tr("app.artifact.none")
    } else {
        values.join(" + ")
    }
}

/// Nomes que "Atualizar pendentes" deve processar: apenas a lista visível
/// (filtro + busca), mapeados e com behind == true, como na v1.
pub fn pending_update_names(
    items: &[ScannedItem],
    checked: &HashMap<String, CheckedItem>,
    filter: Filter,
    query: &str,
) -> Vec<String> {
    visible_rows(items, checked, filter, query)
        .into_iter()
        .filter(|item| {
            item.mapped
                && checked
                    .get(&item.name)
                    .is_some_and(|c| c.behind == Some(true) && c.error.is_none())
        })
        .map(|item| item.name)
        .collect()
}

/// Resumo simples da última checagem (ISO 8601 UTC convertido para hora local).
pub fn format_last_check(value: Option<&str>) -> String {
    let Some(raw) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return tr("app.library.last_check_never");
    };
    let formatted = chrono::DateTime::parse_from_rfc3339(raw)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| {
            raw.chars()
                .take_while(|c| *c != '+')
                .take(16)
                .collect::<String>()
                .replace('T', " ")
        });
    format!("{}: {formatted}", tr("app.library.last_check"))
}

pub fn latest_check(items: &[ScannedItem]) -> Option<String> {
    items
        .iter()
        .filter_map(|item| item.last_check.clone())
        .max()
}

pub fn suggestion_query(item: &ScannedItem) -> String {
    item.suggested_repo
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| item.name.clone())
}

pub fn format_size(bytes: Option<f64>) -> String {
    let Some(value) = bytes else {
        return "?".to_string();
    };
    if !value.is_finite() || value < 0.0 {
        return "?".to_string();
    }
    let units = ["B", "KB", "MB", "GB"];
    let mut amount = value;
    let mut index = 0;
    while amount >= 1024.0 && index < units.len() - 1 {
        amount /= 1024.0;
        index += 1;
    }
    let rendered = if index == 0 || amount >= 100.0 {
        format!("{:.0}", amount.round())
    } else {
        format!("{amount:.1}").replace('.', ",")
    };
    format!("{rendered} {}", units[index])
}

pub fn short_sha(sha: Option<&str>) -> String {
    match sha {
        Some(value) if !value.is_empty() => value.chars().take(7).collect(),
        _ => "—".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str) -> ScannedItem {
        ScannedItem {
            name: name.to_string(),
            mapped: true,
            branch: "main".into(),
            github_url: Some(format!("https://github.com/acme/{name}")),
            owner: Some("acme".into()),
            repo: Some(name.into()),
            ..ScannedItem::default()
        }
    }

    fn checked(item: &ScannedItem, behind: Option<bool>, error: Option<&str>) -> CheckedItem {
        let mut c = CheckedItem::from_scanned(item.clone());
        c.behind = behind;
        c.error = error.map(ToString::to_string);
        c
    }

    fn pt_br() {
        rust_i18n::set_locale("pt-BR");
    }

    #[test]
    fn format_size_porta_testes_js() {
        pt_br();
        assert_eq!(format_size(Some(0.0)), "0 B");
        assert_eq!(format_size(Some(1.0)), "1 B");
        assert_eq!(format_size(Some(1024.0)), "1,0 KB");
        assert_eq!(format_size(Some(1536.0)), "1,5 KB");
        assert_eq!(format_size(Some(123456789.0)), "118 MB");
        assert_eq!(format_size(Some(f64::NAN)), "?");
        assert_eq!(format_size(Some(-5.0)), "?");
        assert_eq!(format_size(None), "?");
    }

    #[test]
    fn short_sha_and_status_precedence() {
        pt_br();
        assert_eq!(short_sha(Some("0123456789abcdef")), "0123456");
        assert_eq!(short_sha(None), "—");
        let mut unmapped = item("x");
        unmapped.mapped = false;
        let with_error = checked(&unmapped, Some(false), Some("falhou"));
        assert_eq!(status_kind(&unmapped, Some(&with_error)), StatusKind::Error);
        assert_eq!(status_kind(&unmapped, None), StatusKind::Unmapped);
        let mapped = item("y");
        assert_eq!(
            status_kind(&mapped, Some(&checked(&mapped, Some(true), None))),
            StatusKind::Behind
        );
        assert_eq!(
            status_kind(&mapped, Some(&checked(&mapped, Some(false), None))),
            StatusKind::Ready
        );
        assert_eq!(status_kind(&mapped, None), StatusKind::Pending);
    }

    #[test]
    fn counts_review_and_attention_count_once() {
        pt_br();
        let mapped = item("ok");
        let mut unmapped_err = item("ruim");
        unmapped_err.mapped = false;
        let mut behind = item("atrasado");
        behind.name = "atrasado".into();
        let mut ready = item("pronto");
        ready.name = "pronto".into();
        let rows = vec![
            mapped.clone(),
            unmapped_err.clone(),
            behind.clone(),
            ready.clone(),
        ];
        let mut checks = HashMap::new();
        checks.insert("ok".into(), checked(&mapped, Some(true), None));
        checks.insert("ruim".into(), checked(&unmapped_err, None, Some("erro")));
        checks.insert("atrasado".into(), checked(&behind, Some(true), None));
        checks.insert("pronto".into(), checked(&ready, Some(false), None));
        let counts = compute_counts(&rows, &checks);
        assert_eq!(counts.all, 4);
        assert_eq!(counts.behind, 2);
        assert_eq!(counts.ready, 1);
        assert_eq!(counts.errors, 1);
        assert_eq!(
            counts.attention, 1,
            "linha sem dono E com erro conta uma vez"
        );
        assert_eq!(review_rows(&rows, &checks, "").len(), 1);
        assert!(review_rows(&rows, &checks, "ok").is_empty());
        assert_eq!(review_rows(&rows, &checks, "ruim").len(), 1);
    }

    #[test]
    fn filters_and_search() {
        pt_br();
        let a = item("Alpha");
        let mut b = item("beta");
        b.mapped = false;
        b.owner = None;
        let rows = vec![a.clone(), b.clone()];
        let mut checks = HashMap::new();
        checks.insert("Alpha".into(), checked(&a, Some(true), None));
        // Linhas de atenção (sem dono/erro) ficam só na fila "Para revisar".
        assert_eq!(visible_rows(&rows, &checks, Filter::All, "").len(), 1);
        assert_eq!(visible_rows(&rows, &checks, Filter::Behind, "").len(), 1);
        assert_eq!(visible_rows(&rows, &checks, Filter::Ready, "").len(), 0);
        assert_eq!(
            visible_rows(&rows, &checks, Filter::All, "acme alpha").len(),
            1
        );
        assert_eq!(visible_rows(&rows, &checks, Filter::All, "BETA").len(), 0);
        assert_eq!(review_rows(&rows, &checks, "BETA").len(), 1);
        assert_eq!(review_rows(&rows, &checks, "alpha").len(), 0);
        assert_eq!(suggestion_query(&b), "beta");
        assert_eq!(Filter::Behind.label(), "Atualizar");
        assert_eq!(StatusKind::Error.label(), "Erro");
        assert_eq!(status_detail(&b, None), "Mapear repositório");
    }

    #[test]
    fn atalhos_e_c_respeitam_opt_out_e_contexto() {
        assert!(shortcut_allowed(true, "e", false, false));
        assert!(shortcut_allowed(true, "C", false, false));
        assert!(!shortcut_allowed(false, "e", false, false));
        assert!(!shortcut_allowed(true, "e", true, false));
        assert!(!shortcut_allowed(true, "e", false, true));
        assert!(!shortcut_allowed(true, "x", false, false));
        assert!(looks_like_path("/home/me/repos"));
        assert!(looks_like_path("~/repos"));
        assert!(!looks_like_path("repos"));
        assert!(!looks_like_path("/"));
        assert!(!looks_like_path(""));
    }

    #[test]
    fn token_badge_segue_precedencia_da_v1() {
        pt_br();
        let limited = token_badge(&TokenStatus {
            configured: true,
            valid: Some(true),
            rate_limited: true,
            ..TokenStatus::default()
        });
        assert_eq!(limited.tone, TokenTone::Warning);
        assert_eq!(limited.title_key, "app.token.rate_limit_title");

        let invalid = token_badge(&TokenStatus {
            configured: true,
            valid: Some(false),
            ..TokenStatus::default()
        });
        assert_eq!(invalid.tone, TokenTone::Error);

        let connected = token_badge(&TokenStatus {
            configured: true,
            valid: Some(true),
            remaining: Some(4711),
            limit: Some(5000),
            ..TokenStatus::default()
        });
        assert_eq!(connected.tone, TokenTone::Success);
        assert_eq!(connected.detail, "4711/5000 requests");

        let no_token = token_badge(&TokenStatus::default());
        assert_eq!(no_token.tone, TokenTone::Warning);
        assert_eq!(no_token.title_key, "app.token.no_token_title");
        assert!(no_token.detail.contains("60"));
    }

    #[test]
    fn artifact_label_batch_and_last_check() {
        pt_br();
        let mut with_dir = item("a");
        with_dir.local_dir = Some("/base/a".into());
        assert_eq!(artifact_label(&with_dir), "pasta");
        with_dir.zip_path = Some("/base/a.zip".into());
        assert_eq!(artifact_label(&with_dir), "pasta + ZIP");
        assert_eq!(artifact_label(&item("b")), "sem artefato");

        let one = item("one");
        let two = item("two");
        let mut checked_map = HashMap::new();
        let mut c1 = checked(&one, Some(true), None);
        c1.behind = Some(true);
        checked_map.insert("one".into(), c1);
        let mut c2 = checked(&two, Some(false), None);
        c2.behind = Some(false);
        checked_map.insert("two".into(), c2);
        assert_eq!(
            pending_update_names(&[one.clone(), two.clone()], &checked_map, Filter::All, ""),
            vec!["one".to_string()]
        );
        assert!(
            pending_update_names(&[one.clone(), two], &checked_map, Filter::Ready, "").is_empty()
        );
        let expected = chrono::DateTime::parse_from_rfc3339("2026-12-24T02:10:11.123Z")
            .unwrap()
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M")
            .to_string();
        assert_eq!(
            format_last_check(Some("2026-12-24T02:10:11.123Z")),
            format!("última checagem: {expected}")
        );
        assert_eq!(format_last_check(None), "nunca checado");
    }
}
