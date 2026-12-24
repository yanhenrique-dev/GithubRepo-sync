use std::collections::HashMap;

use ghs_domain::models::{CheckedItem, ScannedItem};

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
    pub review: usize,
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
        if is_review_row(item, check) {
            counts.review += 1;
        }
    }
    counts
}

pub fn review_rows(
    items: &[ScannedItem],
    checked: &HashMap<String, CheckedItem>,
) -> Vec<ScannedItem> {
    items
        .iter()
        .filter(|item| is_review_row(item, checked.get(&item.name)))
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
            let filter_ok = match filter {
                Filter::All => true,
                Filter::Behind => status_kind(item, check) == StatusKind::Behind,
                Filter::Ready => status_kind(item, check) == StatusKind::Ready,
            };
            if !filter_ok {
                return false;
            }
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
            haystack.contains(&needle)
        })
        .cloned()
        .collect()
}

/// O log só é consultado periodicamente enquanto a view Atividade está ativa.
pub fn should_poll_log(view_is_activity: bool) -> bool {
    view_is_activity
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

pub fn format_speed(bytes_per_second: Option<f64>) -> String {
    let size = format_size(bytes_per_second);
    if size == "?" {
        "?".to_string()
    } else {
        format!("{size}/s")
    }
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
        assert_eq!(format_speed(Some(1024.0)), "1,0 KB/s");
        assert_eq!(format_speed(None), "?");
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
        let mut checked = HashMap::new();
        checked.insert("ok".into(), checked_item(&mapped, Some(true), None));
        checked.insert(
            "ruim".into(),
            checked_item(&unmapped_err, None, Some("erro")),
        );
        checked.insert("atrasado".into(), checked_item(&behind, Some(true), None));
        checked.insert("pronto".into(), checked_item(&ready, Some(false), None));
        let counts = compute_counts(&rows, &checked);
        assert_eq!(counts.all, 4);
        assert_eq!(counts.behind, 2);
        assert_eq!(counts.ready, 1);
        assert_eq!(counts.errors, 1);
        assert_eq!(counts.review, 1);
        assert_eq!(
            counts.attention, 1,
            "linha sem dono E com erro conta uma vez"
        );
        assert_eq!(review_rows(&rows, &checked).len(), 1);
    }

    fn checked_item(item: &ScannedItem, behind: Option<bool>, error: Option<&str>) -> CheckedItem {
        checked(item, behind, error)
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
        assert_eq!(visible_rows(&rows, &checks, Filter::All, "").len(), 2);
        assert_eq!(visible_rows(&rows, &checks, Filter::Behind, "").len(), 1);
        assert_eq!(visible_rows(&rows, &checks, Filter::Ready, "").len(), 0);
        assert_eq!(
            visible_rows(&rows, &checks, Filter::All, "acme alpha").len(),
            1
        );
        assert_eq!(visible_rows(&rows, &checks, Filter::All, "BETA").len(), 1);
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
        assert!(should_poll_log(true));
        assert!(!should_poll_log(false));
    }
}
