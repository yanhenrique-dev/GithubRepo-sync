//! GithubRepo-sync desktop — frontend nativo em GPUI Kit 1.1.0.
//!
//! M5/M6: shell com Biblioteca (DataTable virtual, filtros/busca, fila Para
//! revisar, mapeamento inline com sugestões, progresso em tempo real),
//! Atividade e Preferências ligado ao backend Rust local.
#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::Arc;

use ghs_adapters::github::ReqwestGitHubClient;
use ghs_adapters::scanner::FsDiscovery;
use ghs_adapters::settings::FsSettings;
use ghs_adapters::state::FsStateStore;
use ghs_adapters::updater::FsArtifactUpdater;
use ghs_application::ports::SettingsStore;
use ghs_application::{AppService, LogBus, ProgressBus};
use ghs_desktop::model::{
    Filter, StatusKind, compute_counts, format_size, review_rows, short_sha, status_detail,
    status_kind, suggestion_query, visible_rows,
};
use ghs_domain::models::{CheckedItem, ProgressResponse, ScannedItem, Suggestion, TokenStatus};
use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    label::Label,
    notification::NotificationType,
    progress::Progress,
    switch::Switch,
    table::{Column, DataTable, TableDelegate, TableState},
    tag::Tag,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum AppView {
    Library,
    Activity,
    Settings,
}

#[derive(Clone)]
enum ConfirmAction {
    Update(String),
    Rollback(String),
}

#[derive(Clone)]
enum TableAction {
    Update(String),
    Rollback(String),
    Map(String),
}

struct LibraryTableDelegate {
    rows: Vec<ScannedItem>,
    checked: HashMap<String, CheckedItem>,
    columns: Vec<Column>,
    actions: tokio::sync::mpsc::UnboundedSender<TableAction>,
}

impl LibraryTableDelegate {
    fn new(actions: tokio::sync::mpsc::UnboundedSender<TableAction>) -> Self {
        Self {
            rows: Vec::new(),
            checked: HashMap::new(),
            columns: vec![
                Column::new("repo", "Repositório").width(230.).sortable(),
                Column::new("status", "Estado").width(140.),
                Column::new("branch", "Branch").width(110.),
                Column::new("local", "Local").width(85.),
                Column::new("remote", "Remoto").width(85.),
                Column::new("actions", "Ações").width(250.),
            ],
            actions,
        }
    }

    fn set_data(&mut self, rows: Vec<ScannedItem>, checked: HashMap<String, CheckedItem>) {
        self.rows = rows;
        self.checked = checked;
    }
}

impl TableDelegate for LibraryTableDelegate {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        self.columns[col_ix].clone()
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(item) = self.rows.get(row_ix).cloned() else {
            return div().into_any_element();
        };
        let checked = self.checked.get(&item.name).cloned();
        let theme = cx.theme();
        match col_ix {
            0 => {
                let sub = match (&item.owner, &item.repo) {
                    (Some(owner), Some(repo)) => format!("{owner}/{repo}"),
                    _ => item
                        .suggested_repo
                        .clone()
                        .unwrap_or_else(|| "sem vínculo".to_string()),
                };
                v_flex()
                    .gap_1()
                    .child(Label::new(item.name.clone()))
                    .child(Label::new(sub).text_xs().text_color(theme.muted_foreground))
                    .into_any_element()
            }
            1 => {
                let kind = status_kind(&item, checked.as_ref());
                let detail = status_detail(&item, checked.as_ref());
                let tag = match kind {
                    StatusKind::Error => Tag::danger().small().child(kind.label()),
                    StatusKind::Unmapped => Tag::warning().small().child(kind.label()),
                    StatusKind::Behind => Tag::warning().small().child(kind.label()),
                    StatusKind::Ready => Tag::success().small().child(kind.label()),
                    StatusKind::Pending => Tag::secondary().small().child(kind.label()),
                };
                v_flex()
                    .gap_1()
                    .child(tag)
                    .child(
                        Label::new(detail)
                            .text_xs()
                            .text_color(theme.muted_foreground),
                    )
                    .into_any_element()
            }
            2 => Label::new(item.branch.clone()).text_xs().into_any_element(),
            3 => Label::new(short_sha(item.local_sha.as_deref()))
                .text_xs()
                .into_any_element(),
            4 => Label::new(short_sha(
                checked.as_ref().and_then(|c| c.remote_sha.as_deref()),
            ))
            .text_xs()
            .into_any_element(),
            5 => {
                let sender = self.actions.clone();
                let can_rollback = checked
                    .as_ref()
                    .map(|c| c.item.can_rollback)
                    .unwrap_or(item.can_rollback);
                if !item.mapped {
                    let name = item.name.clone();
                    let sender_map = sender.clone();
                    return Button::new(format!("row-map-{}", item.name))
                        .primary()
                        .small()
                        .label("Mapear")
                        .on_click(move |_, _, _| {
                            let _ = sender_map.send(TableAction::Map(name.clone()));
                        })
                        .into_any_element();
                }
                let name_update = item.name.clone();
                let name_rollback = item.name.clone();
                let mut actions = h_flex().gap_1().items_center();
                let sender_update = sender.clone();
                actions = actions.child(
                    Button::new(format!("row-update-{}", item.name))
                        .primary()
                        .small()
                        .label("Atualizar")
                        .on_click(move |_, _, _| {
                            let _ = sender_update.send(TableAction::Update(name_update.clone()));
                        }),
                );
                if can_rollback {
                    let sender_rollback = sender;
                    actions = actions.child(
                        Button::new(format!("row-rollback-{}", item.name))
                            .warning()
                            .small()
                            .label("Reverter")
                            .on_click(move |_, _, _| {
                                let _ = sender_rollback
                                    .send(TableAction::Rollback(name_rollback.clone()));
                            }),
                    );
                }
                actions.into_any_element()
            }
            _ => div().into_any_element(),
        }
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &App) -> Option<SharedString> {
        let item = self.rows.get(row_ix)?;
        let checked = self.checked.get(&item.name);
        let text = match col_ix {
            0 => item.name.clone(),
            1 => status_kind(item, checked).label().to_string(),
            2 => item.branch.clone(),
            3 => short_sha(item.local_sha.as_deref()),
            4 => short_sha(checked.and_then(|c| c.remote_sha.as_deref())),
            _ => String::new(),
        };
        Some(text.into())
    }
}

struct GithubRepoSyncApp {
    service: Arc<AppService>,
    runtime: Arc<tokio::runtime::Runtime>,
    view: AppView,
    dark: bool,
    path_input: Entity<InputState>,
    token_input: Entity<InputState>,
    search_input: Entity<InputState>,
    map_url_input: Entity<InputState>,
    map_branch_input: Entity<InputState>,
    base_path: String,
    rows: Vec<ScannedItem>,
    checked: HashMap<String, CheckedItem>,
    token_status: TokenStatus,
    auto_scan: bool,
    zip_only: bool,
    backup: bool,
    shortcuts: bool,
    filter: Filter,
    search: String,
    map_target: Option<String>,
    map_suggestions: Vec<Suggestion>,
    map_busy: bool,
    progress: Option<ProgressResponse>,
    busy: bool,
    status: String,
    confirm: Option<ConfirmAction>,
    table_state: Entity<TableState<LibraryTableDelegate>>,
    subscriptions: Vec<Subscription>,
    task: Option<Task<()>>,
    action_task: Option<Task<()>>,
    progress_task: Option<Task<()>>,
    map_task: Option<Task<()>>,
}

impl GithubRepoSyncApp {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings: Arc<dyn SettingsStore> =
            Arc::new(FsSettings::new(FsSettings::default_path()));
        let log = Arc::new(LogBus::new(300, settings.log_file()));
        let state_store = Arc::new(FsStateStore::new());
        let discovery = Arc::new(FsDiscovery::new(state_store.clone()));
        let github = Arc::new(ReqwestGitHubClient::new(settings.clone()));
        let progress = Arc::new(ProgressBus::new());
        let progress_for_bridge = progress.clone();
        let updater = Arc::new(FsArtifactUpdater::new(
            state_store.clone(),
            progress.clone(),
        ));
        let service = Arc::new(AppService::new(
            state_store,
            discovery,
            github,
            updater,
            settings,
            progress,
            log,
            env!("CARGO_PKG_VERSION"),
        ));
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("tokio runtime"),
        );
        let token_status = TokenStatus::default();
        let path_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Cole o caminho da pasta de repositórios…")
        });
        let token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("ghp_… ou github_pat_…")
        });
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Buscar por nome, dono ou repo…"));
        let map_url_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://github.com/owner/repo"));
        let map_branch_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("branch (opcional)"));
        let (action_tx, action_rx) = tokio::sync::mpsc::unbounded_channel::<TableAction>();
        let table_state =
            cx.new(|cx| TableState::new(LibraryTableDelegate::new(action_tx), window, cx));
        let mut app = Self {
            service,
            runtime,
            view: AppView::Library,
            dark: true,
            path_input,
            token_input,
            search_input,
            map_url_input,
            map_branch_input,
            base_path: String::new(),
            rows: Vec::new(),
            checked: HashMap::new(),
            token_status,
            auto_scan: true,
            zip_only: false,
            backup: true,
            shortcuts: true,
            filter: Filter::All,
            search: String::new(),
            map_target: None,
            map_suggestions: Vec::new(),
            map_busy: false,
            progress: None,
            busy: false,
            status: "Pronto.".to_string(),
            confirm: None,
            table_state,
            subscriptions: Vec::new(),
            task: None,
            action_task: None,
            progress_task: None,
            map_task: None,
        };

        let search_sub = cx.subscribe(&app.search_input, |this, _input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.search = this.search_input.read(cx).value().to_string();
                this.sync_table(cx);
                cx.notify();
            }
        });
        app.subscriptions.push(search_sub);

        app.action_task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut rx = action_rx;
            while let Some(action) = rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| match action {
                    TableAction::Update(name) => {
                        this.confirm = Some(ConfirmAction::Update(name));
                        cx.notify();
                    }
                    TableAction::Rollback(name) => {
                        this.confirm = Some(ConfirmAction::Rollback(name));
                        cx.notify();
                    }
                    TableAction::Map(name) => this.open_map(name, window, cx),
                });
            }
        }));

        let (progress_tx, progress_rx) = tokio::sync::mpsc::unbounded_channel::<ProgressResponse>();
        let bridge_runtime = app.runtime.clone();
        bridge_runtime.spawn(async move {
            let mut sub = progress_for_bridge.subscribe();
            loop {
                match sub.recv().await {
                    Ok(event) => {
                        if progress_tx.send(event).is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        });
        app.progress_task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut rx = progress_rx;
            while let Some(event) = rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.on_progress(event, window, cx);
                });
            }
        }));

        let service = app.service.clone();
        let runtime = app.runtime.clone();
        app.task = Some(cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move { service.token_status().await })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(status) = result {
                    this.token_status = status;
                }
                cx.notify();
            });
        }));
        app
    }

    fn path_value(&self, cx: &App) -> String {
        self.path_input.read(cx).value().to_string()
    }

    fn token_value(&self, cx: &App) -> String {
        self.token_input.read(cx).value().to_string()
    }

    fn effective_path(&self, cx: &App) -> String {
        if self.base_path.is_empty() {
            self.path_value(cx)
        } else {
            self.base_path.clone()
        }
    }

    fn show(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        kind: NotificationType,
        message: impl Into<String>,
    ) {
        let message = message.into();
        self.status = message.clone();
        cx.notify();
        window.push_notification((kind, message), cx);
    }

    fn on_progress(
        &mut self,
        event: ProgressResponse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.active {
            if let Some(name) = &event.name {
                self.status = format!("Baixando {name}…");
            }
            self.progress = Some(event);
        } else {
            match event.phase.as_deref() {
                Some("done") => {
                    if let Some(name) = event.name {
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("Download de {name} concluído."),
                            ),
                            cx,
                        );
                    }
                }
                Some("error") => {
                    if let Some(name) = event.name {
                        window.push_notification(
                            (
                                NotificationType::Error,
                                format!("Download de {name} falhou."),
                            ),
                            cx,
                        );
                    }
                }
                _ => {}
            }
            self.progress = None;
        }
        cx.notify();
    }

    fn apply_rows(
        &mut self,
        rows: Vec<ScannedItem>,
        checked: HashMap<String, CheckedItem>,
        cx: &mut Context<Self>,
    ) {
        self.rows = rows;
        self.checked = checked;
        self.sync_table(cx);
    }

    fn sync_table(&mut self, cx: &mut Context<Self>) {
        let visible = visible_rows(&self.rows, &self.checked, self.filter, &self.search);
        let checked = self.checked.clone();
        self.table_state.update(cx, |state, cx| {
            state.delegate_mut().set_data(visible, checked);
            state.refresh(cx);
        });
    }

    fn run_scan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path_value(cx);
        if path.trim().is_empty() {
            self.show(
                window,
                cx,
                NotificationType::Warning,
                "Informe o caminho da pasta.",
            );
            return;
        }
        self.busy = true;
        self.status = "Escaneando…".to_string();
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        let path_clone = path.clone();
        let auto = self.auto_scan;
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let scan = service.scan(&path_clone).await?;
                    let check = if auto && !scan.items.is_empty() {
                        service.check(&path_clone).await.ok()
                    } else {
                        None
                    };
                    Ok::<_, ghs_domain::DomainError>((scan, check))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok((scan, check))) => {
                        this.base_path = scan.path.clone();
                        this.zip_only = scan.zip_only;
                        this.backup = scan.backup;
                        let checked = check
                            .map(|response| {
                                response
                                    .items
                                    .into_iter()
                                    .map(|item| (item.item.name.clone(), item))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let count = scan.items.len();
                        this.apply_rows(scan.items, checked, cx);
                        this.status = format!("{count} repositório(s) em {}", scan.path);
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("Scan concluído: {count} item(ns)."),
                            ),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        let message = err.to_string();
                        this.status = message.clone();
                        window.push_notification((NotificationType::Error, message), cx);
                    }
                    Err(_) => {
                        this.status = "Tarefa cancelada".to_string();
                    }
                }
                cx.notify();
            });
        }));
    }

    fn run_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.effective_path(cx);
        if path.trim().is_empty() {
            self.show(
                window,
                cx,
                NotificationType::Warning,
                "Escaneie uma pasta primeiro.",
            );
            return;
        }
        self.busy = true;
        self.status = "Checando GitHub…".to_string();
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move { service.check(&path).await })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(response)) => {
                        let count = response.items.len();
                        let errors = response.items.iter().filter(|i| i.error.is_some()).count();
                        let checked = response
                            .items
                            .into_iter()
                            .map(|item| (item.item.name.clone(), item))
                            .collect();
                        let rows = this.rows.clone();
                        this.apply_rows(rows, checked, cx);
                        this.status = format!("Check: {count} repo(s), {errors} erro(s).");
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("Check concluído: {count} repo(s)."),
                            ),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = "Tarefa cancelada".to_string();
                    }
                }
                cx.notify();
            });
        }));
    }

    fn run_update(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.effective_path(cx);
        self.busy = true;
        self.status = format!("Atualizando {name}…");
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        let name_async = name.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let updated = service.update_artifact(&path, &name_async).await?;
                    let check = service.check(&path).await.ok();
                    Ok::<_, ghs_domain::DomainError>((updated, check))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok((updated, check))) => {
                        if let Some(check) = check {
                            let checked = check
                                .items
                                .into_iter()
                                .map(|item| (item.item.name.clone(), item))
                                .collect();
                            let rows = this.rows.clone();
                            this.apply_rows(rows, checked, cx);
                        }
                        let short = short_sha(Some(&updated.remote_sha));
                        this.status = format!("{name} atualizado para {short}.");
                        window.push_notification(
                            (NotificationType::Success, format!("{name} atualizado.")),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = "Tarefa cancelada".to_string();
                    }
                }
                cx.notify();
            });
        }));
    }

    fn run_rollback(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.effective_path(cx);
        self.busy = true;
        self.status = format!("Revertendo {name}…");
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        let name_async = name.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let rolled = service.rollback(&path, &name_async).await?;
                    let scan = service.scan(&path).await.ok();
                    Ok::<_, ghs_domain::DomainError>((rolled, scan))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok((_rolled, scan))) => {
                        if let Some(scan) = scan {
                            let rows = scan.items;
                            let checked = this.checked.clone();
                            this.apply_rows(rows, checked, cx);
                        }
                        this.status = format!("{name} revertido.");
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("{name} revertido para o backup."),
                            ),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = "Tarefa cancelada".to_string();
                    }
                }
                cx.notify();
            });
        }));
    }

    fn open_map(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.rows.iter().find(|item| item.name == name).cloned() else {
            return;
        };
        self.map_target = Some(name.clone());
        self.map_suggestions.clear();
        let url = item.github_url.clone().unwrap_or_default();
        let branch = if item.branch_explicit {
            item.branch.clone()
        } else {
            String::new()
        };
        self.map_url_input.update(cx, |state, cx| {
            state.set_value(url, window, cx);
        });
        self.map_branch_input.update(cx, |state, cx| {
            state.set_value(branch, window, cx);
        });
        self.fetch_suggestions(&name, window, cx);
        cx.notify();
    }

    fn fetch_suggestions(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.rows.iter().find(|item| item.name == name).cloned() else {
            return;
        };
        let query = suggestion_query(&item);
        if query.chars().count() < 2 {
            self.map_suggestions.clear();
            return;
        }
        self.map_busy = true;
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.map_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move { service.suggest(&query).await })
                .await;
            let _ = this.update_in(cx, |this, _window, cx| {
                this.map_busy = false;
                if let Ok(Ok(response)) = result {
                    this.map_suggestions = response.items;
                }
                cx.notify();
            });
        }));
    }

    fn save_map(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.map_url_input.read(cx).value().to_string();
        if url.trim().is_empty() {
            self.show(
                window,
                cx,
                NotificationType::Warning,
                "Informe a URL do GitHub.",
            );
            return;
        }
        let branch_raw = self.map_branch_input.read(cx).value().to_string();
        let branch = {
            let trimmed = branch_raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        };
        let path = if self.base_path.is_empty() {
            self.path_value(cx)
        } else {
            self.base_path.clone()
        };
        self.busy = true;
        self.status = format!("Salvando mapeamento de {name}…");
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        let name_async = name.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    service
                        .map(&path, &name_async, &url, branch.as_deref())
                        .await?;
                    let scan = service.scan(&path).await?;
                    let check = if !scan.items.is_empty() {
                        service.check(&path).await.ok()
                    } else {
                        None
                    };
                    Ok::<_, ghs_domain::DomainError>((scan, check))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok((scan, check))) => {
                        let checked = check
                            .map(|response| {
                                response
                                    .items
                                    .into_iter()
                                    .map(|item| (item.item.name.clone(), item))
                                    .collect()
                            })
                            .unwrap_or_default();
                        this.map_target = None;
                        this.map_suggestions.clear();
                        this.apply_rows(scan.items, checked, cx);
                        this.status = format!("Mapeamento de {name} salvo.");
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("{name} mapeado para GitHub."),
                            ),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = "Tarefa cancelada".to_string();
                    }
                }
                cx.notify();
            });
        }));
    }

    fn apply_flag(&mut self, cx: &mut Context<Self>, key: &'static str, value: bool) {
        let path = self.effective_path(cx);
        if path.trim().is_empty() {
            return;
        }
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    match key {
                        "zip_only" => service.set_mode(&path, value).map(|_| ()),
                        "backup" => service.set_backup(&path, value).map(|_| ()),
                        _ => Ok(()),
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(Err(err)) = result {
                    this.status = err.to_string();
                }
                cx.notify();
            });
        }));
    }

    fn save_token(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let token = self.token_value(cx);
        if token.trim().is_empty() {
            self.show(
                window,
                cx,
                NotificationType::Warning,
                "Cole um token antes de salvar.",
            );
            return;
        }
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let saved = service.set_token(&token).await?;
                    let status = service.token_status().await;
                    Ok::<_, ghs_domain::DomainError>((saved, status))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(Ok((_, status))) => {
                        this.token_status = status;
                        window.push_notification(
                            (NotificationType::Success, "Token salvo em .env local."),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        }));
    }

    fn remove_token(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move { service.delete_token().await })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(Ok(_)) => {
                        this.token_status = TokenStatus::default();
                        window.push_notification(
                            (NotificationType::Success, "Token removido do .env local."),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        }));
    }

    fn render_topbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let nav_button = |id: &'static str, label: &'static str, view: AppView, active: AppView| {
            let button = Button::new(id).label(label).small();
            let button = if active == view {
                button.primary()
            } else {
                button.ghost()
            };
            button.on_click(cx.listener(move |this, _, _, cx| {
                this.view = view;
                cx.notify();
            }))
        };
        h_flex()
            .h(px(56.))
            .px_4()
            .gap_3()
            .items_center()
            .justify_between()
            .border_b(px(1.))
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(Label::new("GithubRepo-sync").text_lg())
                    .child(
                        Label::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .text_sm()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(nav_button(
                        "nav-library",
                        "Biblioteca",
                        AppView::Library,
                        self.view,
                    ))
                    .child(nav_button(
                        "nav-activity",
                        "Atividade",
                        AppView::Activity,
                        self.view,
                    ))
                    .child(nav_button(
                        "nav-settings",
                        "Preferências",
                        AppView::Settings,
                        self.view,
                    )),
            )
            .child(
                h_flex().items_center().gap_2().child(
                    Button::new("toggle-theme")
                        .ghost()
                        .small()
                        .label(if self.dark { "Claro" } else { "Escuro" })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.dark = !this.dark;
                            let mode = if this.dark {
                                gpui_kit::component::ThemeMode::Dark
                            } else {
                                gpui_kit::component::ThemeMode::Light
                            };
                            gpui_kit::component::Theme::change(mode, Some(window), cx);
                            cx.notify();
                        })),
                ),
            )
    }

    fn render_filter_bar(
        &self,
        counts: &ghs_desktop::model::Counts,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let filter_button = |filter: Filter, label: String| {
            let button = Button::new(format!("filter-{}", filter.label()))
                .small()
                .label(label);
            let button = if self.filter == filter {
                button.primary()
            } else {
                button.ghost()
            };
            button.on_click(cx.listener(move |this, _, _, cx| {
                this.filter = filter;
                this.sync_table(cx);
                cx.notify();
            }))
        };
        h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(Input::new(&self.search_input).cleanable(true).w(px(260.)))
            .child(filter_button(
                Filter::All,
                format!("Todos ({})", counts.all),
            ))
            .child(filter_button(
                Filter::Behind,
                format!("Atualizar ({})", counts.behind),
            ))
            .child(filter_button(
                Filter::Ready,
                format!("Em dia ({})", counts.ready),
            ))
            .child(
                Tag::danger()
                    .small()
                    .child(format!("Revisar: {}", counts.review)),
            )
    }

    fn render_map_form(&self, name: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let name_save = name.to_string();
        let name_suggest = name.to_string();
        v_flex()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Input::new(&self.map_url_input).cleanable(true).flex_1())
                    .child(
                        Input::new(&self.map_branch_input)
                            .cleanable(true)
                            .w(px(170.)),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(
                        Button::new("map-suggest")
                            .ghost()
                            .small()
                            .label(if self.map_busy {
                                "Buscando sugestões…"
                            } else {
                                "Buscar sugestões"
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.fetch_suggestions(&name_suggest, window, cx);
                            })),
                    )
                    .child(
                        Button::new("map-save")
                            .primary()
                            .small()
                            .label("Salvar mapeamento")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.save_map(name_save.clone(), window, cx);
                            })),
                    )
                    .child(
                        Button::new("map-cancel")
                            .ghost()
                            .small()
                            .label("Cancelar")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.map_target = None;
                                this.map_suggestions.clear();
                                cx.notify();
                            })),
                    ),
            )
            .when(!self.map_suggestions.is_empty(), |el| {
                let mut suggestions = h_flex().gap_2().flex_wrap();
                for (index, suggestion) in self.map_suggestions.iter().enumerate() {
                    let label = suggestion
                        .full_name
                        .clone()
                        .or_else(|| suggestion.url.clone())
                        .unwrap_or_else(|| "?".to_string());
                    let url = suggestion
                        .url
                        .clone()
                        .unwrap_or_else(|| format!("https://github.com/{label}"));
                    let detail = suggestion
                        .description
                        .clone()
                        .map(|d| format!(" — {d}"))
                        .unwrap_or_default();
                    suggestions = suggestions.child(
                        Button::new(format!("suggestion-{index}"))
                            .ghost()
                            .small()
                            .label(format!("{label}{detail}"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.map_url_input.update(cx, |state, cx| {
                                    state.set_value(url.clone(), window, cx);
                                });
                                cx.notify();
                            })),
                    );
                }
                el.child(
                    v_flex()
                        .gap_1()
                        .child(
                            Label::new("Sugestões do GitHub")
                                .text_xs()
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child(suggestions),
                )
            })
    }

    fn render_review_row(
        &self,
        item: &ScannedItem,
        checked: Option<&CheckedItem>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let kind = status_kind(item, checked);
        let detail = status_detail(item, checked);
        let name_map = item.name.clone();
        let is_open = self.map_target.as_deref() == Some(item.name.as_str());
        v_flex()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().group_box)
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .justify_between()
                    .child(
                        v_flex().gap_1().child(Label::new(item.name.clone())).child(
                            Label::new(detail)
                                .text_xs()
                                .text_color(cx.theme().muted_foreground),
                        ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(match kind {
                                StatusKind::Error => Tag::danger().small().child(kind.label()),
                                StatusKind::Unmapped => Tag::warning().small().child(kind.label()),
                                StatusKind::Behind => Tag::warning().small().child(kind.label()),
                                StatusKind::Ready => Tag::success().small().child(kind.label()),
                                StatusKind::Pending => Tag::secondary().small().child(kind.label()),
                            })
                            .child(
                                Button::new(format!("review-map-{}", item.name))
                                    .primary()
                                    .small()
                                    .label(if is_open { "Fechar mapa" } else { "Mapear" })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if this.map_target.as_deref() == Some(name_map.as_str()) {
                                            this.map_target = None;
                                            this.map_suggestions.clear();
                                            cx.notify();
                                        } else {
                                            this.open_map(name_map.clone(), window, cx);
                                        }
                                    })),
                            ),
                    ),
            )
            .when(is_open, |el| el.child(self.render_map_form(&item.name, cx)))
    }

    fn render_library(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let counts = compute_counts(&self.rows, &self.checked);
        let review = review_rows(&self.rows, &self.checked);
        let review_elements: Vec<AnyElement> = review
            .iter()
            .map(|item| {
                self.render_review_row(item, self.checked.get(&item.name), cx)
                    .into_any_element()
            })
            .collect();
        let filtered_count =
            visible_rows(&self.rows, &self.checked, self.filter, &self.search).len();
        let content = if self.rows.is_empty() {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Label::new("Nenhum repositório escaneado ainda.").text_lg())
                .child(
                    Label::new("Informe a pasta acima e clique em Escanear.")
                        .text_color(cx.theme().muted_foreground),
                )
                .into_any_element()
        } else if filtered_count == 0 {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Label::new("Nenhum repositório corresponde ao filtro.").text_lg())
                .child(
                    Button::new("clear-filter")
                        .ghost()
                        .small()
                        .label("Limpar filtro")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.filter = Filter::All;
                            this.search.clear();
                            this.search_input.update(cx, |state, cx| {
                                state.set_value("", window, cx);
                            });
                            this.sync_table(cx);
                            cx.notify();
                        })),
                )
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(
                    DataTable::new(&self.table_state)
                        .stripe(true)
                        .accessibility_label("Repositórios"),
                )
                .into_any_element()
        };

        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .p_4()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Input::new(&self.path_input).cleanable(true).flex_1())
                    .child(
                        Button::new("scan")
                            .primary()
                            .label("Escanear")
                            .loading(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.run_scan(window, cx))),
                    )
                    .child(
                        Button::new("check").ghost().label("Checar").on_click(
                            cx.listener(|this, _, window, cx| this.run_check(window, cx)),
                        ),
                    ),
            )
            .when_some(self.progress.clone(), |el, progress| {
                let name = progress.name.clone().unwrap_or_default();
                let percent = progress.percent.unwrap_or(0.0) as f32;
                let indeterminate = progress.percent.is_none();
                let detail = match (progress.downloaded, progress.total) {
                    (downloaded, Some(total)) => format!(
                        "{} de {}",
                        format_size(Some(downloaded as f64)),
                        format_size(Some(total as f64))
                    ),
                    (downloaded, None) => format_size(Some(downloaded as f64)),
                };
                el.child(
                    v_flex()
                        .gap_1()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().primary)
                        .bg(cx.theme().group_box)
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(Label::new(format!("Baixando {name}…")))
                                .child(
                                    Label::new(detail)
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground),
                                ),
                        )
                        .child(
                            Progress::new("download-progress")
                                .value(percent)
                                .loading(indeterminate),
                        ),
                )
            })
            .when_some(self.confirm.clone(), |el, pending| {
                let (title, detail) = match &pending {
                    ConfirmAction::Update(name) => (
                        format!("Confirmar atualização de {name}?"),
                        if self.backup {
                            "Backup .bak será criado para permitir reversão.".to_string()
                        } else {
                            "Backup desligado: sem reversão após atualizar.".to_string()
                        },
                    ),
                    ConfirmAction::Rollback(name) => (
                        format!("Confirmar reversão de {name}?"),
                        "O conteúdo atual será trocado pelo backup mais antigo.".to_string(),
                    ),
                };
                el.child(
                    h_flex()
                        .p_3()
                        .gap_3()
                        .items_center()
                        .justify_between()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().warning)
                        .bg(cx.theme().group_box)
                        .child(
                            v_flex().gap_1().child(Label::new(title)).child(
                                Label::new(detail)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new("confirm-cancel")
                                        .ghost()
                                        .small()
                                        .label("Cancelar")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("confirm-ok")
                                        .primary()
                                        .small()
                                        .label("Confirmar")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            match this.confirm.take() {
                                                Some(ConfirmAction::Update(name)) => {
                                                    this.run_update(name, window, cx);
                                                }
                                                Some(ConfirmAction::Rollback(name)) => {
                                                    this.run_rollback(name, window, cx);
                                                }
                                                None => {}
                                            }
                                        })),
                                ),
                        ),
                )
            })
            .when(!self.base_path.is_empty(), |el| {
                el.child(
                    Label::new(self.base_path.clone())
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
            })
            .child(self.render_filter_bar(&counts, cx))
            .when(!review.is_empty(), |el| {
                el.child(
                    v_flex()
                        .gap_2()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().group_box)
                        .child(Label::new(format!("Para revisar ({})", review.len())).text_lg())
                        .children(review_elements),
                )
            })
            .child(content)
    }

    fn render_activity(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = self.service.log_lines().lines;
        let mut log = v_flex().gap_1().w_full();
        if lines.is_empty() {
            log = log
                .child(Label::new("Sem atividade ainda.").text_color(cx.theme().muted_foreground));
        } else {
            for line in lines {
                log = log.child(Label::new(line).text_xs().text_color(cx.theme().foreground));
            }
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .p_4()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(Label::new("Atividade").text_lg())
                    .child(
                        Button::new("refresh-log")
                            .ghost()
                            .small()
                            .label("Atualizar")
                            .on_click(cx.listener(|_this, _, _, cx| cx.notify())),
                    ),
            )
            .child(
                div()
                    .id("activity-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().group_box)
                    .child(log),
            )
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("settings-scroll")
            .flex_1()
            .min_h_0()
            .gap_3()
            .p_4()
            .overflow_y_scroll()
            .child(Label::new("Preferências").text_lg())
            .child(
                v_flex()
                    .gap_3()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().group_box)
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                v_flex().child(Label::new("Detecção automática")).child(
                                    Label::new("Escanear e checar ao iniciar um scan.")
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground),
                                ),
                            )
                            .child(Switch::new("sw-auto").checked(self.auto_scan).on_change(
                                cx.listener(|this, checked, _, cx| {
                                    this.auto_scan = *checked;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(Label::new("Modo somente ZIP"))
                            .child(Switch::new("sw-mode").checked(self.zip_only).on_change(
                                cx.listener(|this, checked, _, cx| {
                                    this.zip_only = *checked;
                                    let value = *checked;
                                    this.apply_flag(cx, "zip_only", value);
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(Label::new("Backup antes de trocar"))
                            .child(Switch::new("sw-backup").checked(self.backup).on_change(
                                cx.listener(|this, checked, _, cx| {
                                    this.backup = *checked;
                                    let value = *checked;
                                    this.apply_flag(cx, "backup", value);
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(Label::new("Atalhos de teclado (E/C)"))
                            .child(
                                Switch::new("sw-shortcuts")
                                    .checked(self.shortcuts)
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        this.shortcuts = *checked;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().group_box)
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(Label::new("Conexão com o GitHub"))
                            .child(Tag::info().small().child(if self.token_status.configured {
                                "Token configurado"
                            } else {
                                "Sem token (60/h)"
                            })),
                    )
                    .child(
                        Label::new(
                            "Cole um token só-leitura; ele fica no .env local desta máquina.",
                        )
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Input::new(&self.token_input).cleanable(true).flex_1())
                            .child(
                                Button::new("save-token")
                                    .primary()
                                    .label("Salvar")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_token(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("remove-token")
                                    .ghost()
                                    .label("Remover")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.remove_token(window, cx);
                                    })),
                            ),
                    ),
            )
    }
}

impl Render for GithubRepoSyncApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.view {
            AppView::Library => self.render_library(cx).into_any_element(),
            AppView::Activity => self.render_activity(cx).into_any_element(),
            AppView::Settings => self.render_settings(cx).into_any_element(),
        };
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_topbar(cx))
            .child(content)
            .child(
                h_flex()
                    .h(px(32.))
                    .px_4()
                    .items_center()
                    .justify_between()
                    .border_t(px(1.))
                    .border_color(cx.theme().border)
                    .child(Label::new(self.status.clone()).text_xs())
                    .child(
                        Label::new(if self.busy {
                            "Trabalhando…"
                        } else {
                            "Pronto"
                        })
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                    ),
            )
    }
}

fn main() {
    application().with_assets(assets::Assets).run(|cx| {
        init(cx);
        gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
        open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| GithubRepoSyncApp::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
