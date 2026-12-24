//! GithubRepo-sync desktop — frontend nativo em GPUI Kit 1.1.0.
//!
//! M5/M6: shell com Biblioteca (DataTable virtual, filtros/busca, fila Para
//! revisar, mapeamento inline com sugestões, progresso em tempo real),
//! Atividade e Preferências ligado ao backend Rust local.
#![forbid(unsafe_code)]

rust_i18n::i18n!("locales", fallback = "en");

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use ghs_adapters::github::ReqwestGitHubClient;
use ghs_adapters::scanner::FsDiscovery;
use ghs_adapters::settings::FsSettings;
use ghs_adapters::state::FsStateStore;
use ghs_adapters::updater::FsArtifactUpdater;
use ghs_application::ports::SettingsStore;
use ghs_application::{AppService, LogBus, ProgressBus};
use ghs_desktop::model::{
    Filter, StatusKind, compute_counts, format_size, review_rows, short_sha, shortcut_allowed,
    should_poll_log, status_detail, status_kind, suggestion_query, visible_rows,
};
use ghs_desktop::prefs::{UiPrefs, load_prefs, save_prefs};
use ghs_desktop::tr;
use ghs_domain::models::{CheckedItem, ProgressResponse, ScannedItem, Suggestion, TokenStatus};
use ghs_platform::single_instance::SingleInstance;
use ghs_platform::tray::{TrayAction, run_tray};
use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::component as gpui_component;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    label::Label,
    live_region::LiveRegion,
    notification::NotificationType,
    progress::Progress,
    switch::Switch,
    table::{Column, DataTable, TableDelegate, TableState},
    tag::Tag,
    v_virtual_list,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

gpui_kit::actions!(ghs, [ScanShortcut, CheckShortcut]);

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
                Column::new("repo", tr("app.table.repo"))
                    .width(230.)
                    .sortable(),
                Column::new("status", tr("app.table.status")).width(140.),
                Column::new("branch", tr("app.table.branch")).width(110.),
                Column::new("local", tr("app.table.local")).width(85.),
                Column::new("remote", tr("app.table.remote")).width(85.),
                Column::new("actions", tr("app.table.actions")).width(250.),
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
                        .label(tr("app.actions.map"))
                        .accessibility_id(format!("row-map-{}", item.name))
                        .accessibility_label(format!("{} {}", tr("app.actions.map"), item.name))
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
                        .label(tr("app.actions.update"))
                        .accessibility_id(format!("row-update-{}", item.name))
                        .accessibility_label(format!("{} {}", tr("app.actions.update"), item.name))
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
                            .label(tr("app.actions.rollback"))
                            .accessibility_id(format!("row-rollback-{}", item.name))
                            .accessibility_label(format!(
                                "{} {}",
                                tr("app.actions.rollback"),
                                item.name
                            ))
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
    focus_handle: FocusHandle,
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
    log_lines: Vec<String>,
    log_sizes: Rc<Vec<Size<Pixels>>>,
    log_task: Option<Task<()>>,
    tray_task: Option<Task<()>>,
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
        let initial_logs = service.log_lines().lines;
        let initial_log_sizes: Rc<Vec<Size<Pixels>>> = Rc::new(
            initial_logs
                .iter()
                .map(|_| size(px(300.), px(20.)))
                .collect(),
        );
        let prefs = load_prefs();
        let focus_handle = cx.focus_handle();
        let path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("app.path.placeholder"))
                .default_value(prefs.base_path.clone())
        });
        let token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(tr("app.settings.token_placeholder"))
        });
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("app.search.placeholder")));
        let map_url_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("app.map.url_placeholder")));
        let map_branch_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("app.map.branch_placeholder")));
        let (action_tx, action_rx) = tokio::sync::mpsc::unbounded_channel::<TableAction>();
        let table_state =
            cx.new(|cx| TableState::new(LibraryTableDelegate::new(action_tx), window, cx));
        let mut app = Self {
            service,
            runtime,
            focus_handle,
            view: AppView::Library,
            dark: prefs.dark,
            path_input,
            token_input,
            search_input,
            map_url_input,
            map_branch_input,
            base_path: prefs.base_path.clone(),
            rows: Vec::new(),
            checked: HashMap::new(),
            token_status,
            auto_scan: prefs.auto_scan,
            zip_only: false,
            backup: true,
            shortcuts: prefs.shortcuts,
            filter: Filter::parse_str(&prefs.filter),
            search: String::new(),
            map_target: None,
            map_suggestions: Vec::new(),
            map_busy: false,
            progress: None,
            log_lines: initial_logs,
            log_sizes: initial_log_sizes,
            log_task: None,
            tray_task: None,
            busy: false,
            status: tr("app.status.ready"),
            confirm: None,
            table_state,
            subscriptions: Vec::new(),
            task: None,
            action_task: None,
            progress_task: None,
            map_task: None,
        };
        window.focus(&app.focus_handle, cx);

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

        let (tray_tx, tray_rx) = tokio::sync::mpsc::unbounded_channel::<TrayAction>();
        let tray_runtime = app.runtime.clone();
        tray_runtime.spawn(async move {
            if let Err(err) = run_tray(tray_tx).await {
                eprintln!("GithubRepo-sync: bandeja indisponível: {err}");
            }
        });
        app.tray_task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut rx = tray_rx;
            while let Some(action) = rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| match action {
                    TrayAction::Open => {
                        window.activate_window();
                        this.status = tr("app.status.ready");
                        cx.notify();
                    }
                    TrayAction::Quit => {
                        cx.quit();
                    }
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

    fn persist_prefs(&self) {
        let prefs = UiPrefs {
            dark: self.dark,
            auto_scan: self.auto_scan,
            shortcuts: self.shortcuts,
            base_path: self.base_path.clone(),
            filter: self.filter.as_str().to_string(),
        };
        let _ = save_prefs(&prefs);
    }

    fn refresh_log(&mut self, cx: &mut Context<Self>) {
        let lines = self.service.log_lines().lines;
        self.log_lines = lines;
        self.log_sizes = Rc::new(
            self.log_lines
                .iter()
                .map(|_| size(px(300.), px(20.)))
                .collect(),
        );
        cx.notify();
    }

    fn start_log_polling(&mut self, cx: &mut Context<Self>) {
        self.log_task = None;
        self.refresh_log(cx);
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.log_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let service = service.clone();
                let result = runtime
                    .spawn(async move {
                        tokio::time::sleep(Duration::from_secs(8)).await;
                        service.log_lines()
                    })
                    .await;
                let keep = this
                    .update(cx, |this, cx| {
                        if !should_poll_log(this.view == AppView::Activity) {
                            return false;
                        }
                        if let Ok(lines) = result {
                            this.log_lines = lines.lines;
                            this.log_sizes = Rc::new(
                                this.log_lines
                                    .iter()
                                    .map(|_| size(px(300.), px(20.)))
                                    .collect(),
                            );
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        }));
    }

    fn on_scan_shortcut(&mut self, _: &ScanShortcut, window: &mut Window, cx: &mut Context<Self>) {
        if !shortcut_allowed(self.shortcuts, "e", false, false) {
            return;
        }
        self.run_scan(window, cx);
    }

    fn on_check_shortcut(
        &mut self,
        _: &CheckShortcut,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !shortcut_allowed(self.shortcuts, "c", false, false) {
            return;
        }
        self.run_check(window, cx);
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
                self.status = format!("{} {name}…", tr("app.progress.downloading"));
            }
            self.progress = Some(event);
        } else {
            match event.phase.as_deref() {
                Some("done") => {
                    if let Some(name) = event.name {
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!(
                                    "{} {name} {}",
                                    tr("app.status.download_done"),
                                    tr("app.status.download_done_suffix")
                                ),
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
                                format!(
                                    "{} {name} {}",
                                    tr("app.status.download_failed"),
                                    tr("app.status.download_failed_suffix")
                                ),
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
                tr("app.status.path_required"),
            );
            return;
        }
        self.busy = true;
        self.status = tr("app.status.scanning").to_string();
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
                        this.persist_prefs();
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
                        this.status =
                            format!("{count} {} {}", tr("app.status.items_suffix"), scan.path);
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("{}: {count} item(ns).", tr("app.status.scan_done")),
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
                        this.status = tr("app.status.cancelled").to_string();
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
                tr("app.status.scan_first"),
            );
            return;
        }
        self.busy = true;
        self.status = tr("app.status.checking").to_string();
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
                        this.status = format!(
                            "{}: {count} repo(s), {errors} erro(s).",
                            tr("app.status.check_done")
                        );
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("{}: {count} repo(s).", tr("app.status.check_done")),
                            ),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                    }
                }
                cx.notify();
            });
        }));
    }

    fn run_update(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.effective_path(cx);
        self.busy = true;
        self.status = format!("{} {name}…", tr("app.status.updating"));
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
                        this.status = format!("{name} {} {short}.", tr("app.status.update_done"));
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("{name} {}.", tr("app.status.update_done")),
                            ),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                    }
                }
                cx.notify();
            });
        }));
    }

    fn run_rollback(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.effective_path(cx);
        self.busy = true;
        self.status = format!("{} {name}…", tr("app.status.rolling_back"));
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
                        this.status = format!("{name} {}.", tr("app.status.rollback_done"));
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("{name} {}.", tr("app.status.rollback_done")),
                            ),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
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
                tr("app.status.url_required"),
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
        self.status = format!("{} {name}…", tr("app.status.saving_map"));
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
                        this.status = format!("{name}: {}", tr("app.status.map_saved"));
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("{name} {}.", tr("app.status.map_saved")),
                            ),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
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
                tr("app.status.token_required"),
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
                            (NotificationType::Success, tr("app.status.token_saved")),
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
                            (NotificationType::Success, tr("app.status.token_removed")),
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
        let nav_button = |id: &'static str, label: String, view: AppView, active: AppView| {
            let button = Button::new(id)
                .label(label.clone())
                .accessibility_id(id)
                .accessibility_label(label)
                .small();
            let button = if active == view {
                button.primary()
            } else {
                button.ghost()
            };
            button.on_click(cx.listener(move |this, _, _, cx| {
                this.view = view;
                if view == AppView::Activity {
                    this.start_log_polling(cx);
                } else {
                    this.log_task = None;
                }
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
                        tr("app.nav.library"),
                        AppView::Library,
                        self.view,
                    ))
                    .child(nav_button(
                        "nav-activity",
                        tr("app.nav.activity"),
                        AppView::Activity,
                        self.view,
                    ))
                    .child(nav_button(
                        "nav-settings",
                        tr("app.nav.settings"),
                        AppView::Settings,
                        self.view,
                    )),
            )
            .child(
                h_flex().items_center().gap_2().child(
                    Button::new("toggle-theme")
                        .ghost()
                        .small()
                        .label(if self.dark {
                            tr("app.theme.light")
                        } else {
                            tr("app.theme.dark")
                        })
                        .accessibility_id("toggle-theme")
                        .accessibility_label(if self.dark {
                            tr("app.theme.light")
                        } else {
                            tr("app.theme.dark")
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.dark = !this.dark;
                            let mode = if this.dark {
                                gpui_kit::component::ThemeMode::Dark
                            } else {
                                gpui_kit::component::ThemeMode::Light
                            };
                            gpui_kit::component::Theme::change(mode, Some(window), cx);
                            this.persist_prefs();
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
            let button = Button::new(format!("filter-{}", filter.as_str()))
                .small()
                .label(label.clone())
                .accessibility_id(format!("filter-{}", filter.as_str()))
                .accessibility_label(label);
            let button = if self.filter == filter {
                button.primary()
            } else {
                button.ghost()
            };
            button.on_click(cx.listener(move |this, _, _, cx| {
                this.filter = filter;
                this.persist_prefs();
                this.sync_table(cx);
                cx.notify();
            }))
        };
        h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                Input::new(&self.search_input)
                    .cleanable(true)
                    .aria_label(tr("app.search.placeholder"))
                    .accessibility_id("search-input")
                    .w(px(260.)),
            )
            .child(filter_button(
                Filter::All,
                format!("{} ({})", tr("app.filter.all"), counts.all),
            ))
            .child(filter_button(
                Filter::Behind,
                format!("{} ({})", tr("app.filter.behind"), counts.behind),
            ))
            .child(filter_button(
                Filter::Ready,
                format!("{} ({})", tr("app.filter.ready"), counts.ready),
            ))
            .child(Tag::danger().small().child(format!(
                "{}: {}",
                tr("app.filter.review"),
                counts.review
            )))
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
                    .child(
                        Input::new(&self.map_url_input)
                            .cleanable(true)
                            .aria_label(tr("app.map.url_placeholder"))
                            .accessibility_id("map-url-input")
                            .flex_1(),
                    )
                    .child(
                        Input::new(&self.map_branch_input)
                            .cleanable(true)
                            .aria_label(tr("app.map.branch_placeholder"))
                            .accessibility_id("map-branch-input")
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
                                tr("app.actions.searching")
                            } else {
                                tr("app.actions.search_suggestions")
                            })
                            .accessibility_id("map-suggest")
                            .accessibility_label(tr("app.actions.search_suggestions"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.fetch_suggestions(&name_suggest, window, cx);
                            })),
                    )
                    .child(
                        Button::new("map-save")
                            .primary()
                            .small()
                            .label(tr("app.actions.save_map"))
                            .accessibility_id("map-save")
                            .accessibility_label(tr("app.actions.save_map"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.save_map(name_save.clone(), window, cx);
                            })),
                    )
                    .child(
                        Button::new("map-cancel")
                            .ghost()
                            .small()
                            .label(tr("app.actions.cancel"))
                            .accessibility_id("map-cancel")
                            .accessibility_label(tr("app.actions.cancel"))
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
                            .accessibility_id(format!("suggestion-{index}"))
                            .accessibility_label(format!("{label}{detail}"))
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
                            Label::new(tr("app.map.suggestions_title"))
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
                                    .label(if is_open {
                                        tr("app.actions.close_map")
                                    } else {
                                        tr("app.actions.map")
                                    })
                                    .accessibility_id(format!("review-map-{}", item.name))
                                    .accessibility_label(format!(
                                        "{} {}",
                                        if is_open {
                                            tr("app.actions.close_map")
                                        } else {
                                            tr("app.actions.map")
                                        },
                                        item.name
                                    ))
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
                .child(Label::new(tr("app.library.empty_title")).text_lg())
                .child(
                    Label::new(tr("app.library.empty_body"))
                        .text_color(cx.theme().muted_foreground),
                )
                .into_any_element()
        } else if filtered_count == 0 {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Label::new(tr("app.library.no_match_title")).text_lg())
                .child(
                    Button::new("clear-filter")
                        .ghost()
                        .small()
                        .label(tr("app.actions.clear_filter"))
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
                        .accessibility_id("repo-table")
                        .accessibility_label(tr("app.table.accessibility")),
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
                    .child(
                        Input::new(&self.path_input)
                            .cleanable(true)
                            .aria_label(tr("app.path.placeholder"))
                            .accessibility_id("path-input")
                            .flex_1(),
                    )
                    .child(
                        Button::new("scan")
                            .primary()
                            .label(tr("app.actions.scan"))
                            .accessibility_id("scan")
                            .accessibility_label(tr("app.actions.scan"))
                            .loading(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.run_scan(window, cx))),
                    )
                    .child(
                        Button::new("check")
                            .ghost()
                            .label(tr("app.actions.check"))
                            .accessibility_id("check")
                            .accessibility_label(tr("app.actions.check"))
                            .on_click(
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
                                .child(Label::new(format!(
                                    "{} {name}…",
                                    tr("app.progress.downloading")
                                )))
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
                        format!("{} {name}?", tr("app.confirm.update_title")),
                        if self.backup {
                            tr("app.confirm.backup_on").to_string()
                        } else {
                            tr("app.confirm.backup_off").to_string()
                        },
                    ),
                    ConfirmAction::Rollback(name) => (
                        format!("{} {name}?", tr("app.confirm.rollback_title")),
                        tr("app.confirm.rollback_detail").to_string(),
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
                                        .label(tr("app.actions.cancel"))
                                        .accessibility_id("confirm-cancel")
                                        .accessibility_label(tr("app.actions.cancel"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("confirm-ok")
                                        .primary()
                                        .small()
                                        .label(tr("app.actions.confirm"))
                                        .accessibility_id("confirm-ok")
                                        .accessibility_label(tr("app.actions.confirm"))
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
                        .child(
                            Label::new(format!(
                                "{} ({})",
                                tr("app.library.review_title"),
                                review.len()
                            ))
                            .text_lg(),
                        )
                        .children(review_elements),
                )
            })
            .child(content)
    }

    fn render_activity(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if self.log_lines.is_empty() {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(Label::new(tr("app.activity.empty")).text_color(cx.theme().muted_foreground))
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .rounded_md()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().group_box)
                .child(
                    v_virtual_list(
                        cx.entity().clone(),
                        "activity-log",
                        self.log_sizes.clone(),
                        |this, visible_range, _, cx| {
                            visible_range
                                .map(|ix| {
                                    let line = this.log_lines.get(ix).cloned().unwrap_or_default();
                                    div()
                                        .w_full()
                                        .h(px(20.))
                                        .px_2()
                                        .flex()
                                        .items_center()
                                        .child(
                                            Label::new(line)
                                                .text_xs()
                                                .text_color(cx.theme().foreground),
                                        )
                                        .into_any_element()
                                })
                                .collect::<Vec<_>>()
                        },
                    )
                    .size_full(),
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
                    .items_center()
                    .justify_between()
                    .child(Label::new(tr("app.activity.title")).text_lg())
                    .child(
                        Button::new("refresh-log")
                            .ghost()
                            .small()
                            .label(tr("app.actions.refresh"))
                            .accessibility_id("refresh-log")
                            .accessibility_label(tr("app.actions.refresh"))
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_log(cx))),
                    ),
            )
            .child(body)
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("settings-scroll")
            .flex_1()
            .min_h_0()
            .gap_3()
            .p_4()
            .overflow_y_scroll()
            .child(Label::new(tr("app.nav.settings")).text_lg())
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
                                v_flex()
                                    .child(Label::new(tr("app.settings.auto_title")))
                                    .child(
                                        Label::new(tr("app.settings.auto_body"))
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground),
                                    ),
                            )
                            .child(
                                Switch::new("sw-auto")
                                    .checked(self.auto_scan)
                                    .accessibility_id("sw-auto")
                                    .accessibility_label(tr("app.settings.auto_title"))
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        this.auto_scan = *checked;
                                        this.persist_prefs();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(Label::new(tr("app.settings.mode_title")))
                            .child(
                                Switch::new("sw-mode")
                                    .checked(self.zip_only)
                                    .accessibility_id("sw-mode")
                                    .accessibility_label(tr("app.settings.mode_title"))
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        this.zip_only = *checked;
                                        let value = *checked;
                                        this.apply_flag(cx, "zip_only", value);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(Label::new(tr("app.settings.backup_title")))
                            .child(
                                Switch::new("sw-backup")
                                    .checked(self.backup)
                                    .accessibility_id("sw-backup")
                                    .accessibility_label(tr("app.settings.backup_title"))
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        this.backup = *checked;
                                        let value = *checked;
                                        this.apply_flag(cx, "backup", value);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(Label::new(tr("app.settings.shortcuts_title")))
                            .child(
                                Switch::new("sw-shortcuts")
                                    .checked(self.shortcuts)
                                    .accessibility_id("sw-shortcuts")
                                    .accessibility_label(tr("app.settings.shortcuts_title"))
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        this.shortcuts = *checked;
                                        this.persist_prefs();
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
                            .child(Label::new(tr("app.settings.github_title")))
                            .child(Tag::info().small().child(if self.token_status.configured {
                                tr("app.settings.token_configured")
                            } else {
                                tr("app.settings.no_token")
                            })),
                    )
                    .child(
                        Label::new(tr("app.settings.token_hint"))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                Input::new(&self.token_input)
                                    .cleanable(true)
                                    .aria_label(tr("app.settings.github_title"))
                                    .accessibility_id("token-input")
                                    .flex_1(),
                            )
                            .child(
                                Button::new("save-token")
                                    .primary()
                                    .label(tr("app.actions.save"))
                                    .accessibility_id("save-token")
                                    .accessibility_label(tr("app.actions.save"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_token(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("remove-token")
                                    .ghost()
                                    .label(tr("app.actions.remove"))
                                    .accessibility_id("remove-token")
                                    .accessibility_label(tr("app.actions.remove"))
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
            .track_focus(&self.focus_handle)
            .key_context("GhWorkspace")
            .on_action(cx.listener(Self::on_scan_shortcut))
            .on_action(cx.listener(Self::on_check_shortcut))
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
                    .child(LiveRegion::new("app-status", self.status.clone()).text_xs())
                    .child(
                        Label::new(if self.busy {
                            tr("app.status.working")
                        } else {
                            tr("app.status.ready")
                        })
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                    ),
            )
    }
}

fn main() {
    let _instance = match SingleInstance::acquire_default() {
        Ok(guard) => guard,
        Err(_) => {
            eprintln!("GithubRepo-sync: já está em execução.");
            return;
        }
    };
    application().with_assets(assets::Assets).run(|cx| {
        rust_i18n::extend!(gpui_component);
        gpui_component::set_locale("pt-BR");
        init(cx);
        cx.bind_keys([
            KeyBinding::new("e", ScanShortcut, Some("GhWorkspace && !Input")),
            KeyBinding::new("c", CheckShortcut, Some("GhWorkspace && !Input")),
        ]);
        let prefs = load_prefs();
        let mode = if prefs.dark {
            gpui_component::ThemeMode::Dark
        } else {
            gpui_component::ThemeMode::Light
        };
        gpui_component::Theme::change(mode, None, cx);
        open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| GithubRepoSyncApp::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
