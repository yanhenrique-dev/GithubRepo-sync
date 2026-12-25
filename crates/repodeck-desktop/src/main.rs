//! RepoDeck desktop — frontend nativo em GPUI Kit 1.1.0.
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

use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::component as gpui_component;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    label::Label,
    live_region::LiveRegion,
    notification::NotificationType,
    progress::Progress,
    scroll::ScrollableElement as _,
    switch::Switch,
    table::{Column, DataTable, TableDelegate, TableState},
    tag::Tag,
    v_virtual_list,
};
use gpui_kit::prelude::*;
use gpui_kit::*;
use repodeck_adapters::github::ReqwestGitHubClient;
use repodeck_adapters::scanner::FsDiscovery;
use repodeck_adapters::settings::FsSettings;
use repodeck_adapters::state::FsStateStore;
use repodeck_adapters::updater::FsArtifactUpdater;
use repodeck_application::ports::SettingsStore;
use repodeck_application::{AppService, LogBus, ProgressBus};
use repodeck_desktop::model::{
    Filter, StatusKind, TokenTone, artifact_label, compute_counts, format_last_check, format_size,
    latest_check, looks_like_path, pending_update_names, review_rows, short_sha, shortcut_allowed,
    status_detail, status_kind, suggestion_query, token_badge, visible_rows,
};
use repodeck_desktop::prefs::{UiPrefs, load_prefs, save_prefs};
use repodeck_desktop::tr;
use repodeck_desktop::window::{BRAND_MARK_SVG, desktop_window_options};
use repodeck_domain::models::{
    CheckedItem, ProgressResponse, ScannedItem, Suggestion, TokenStatus,
};
use repodeck_platform::single_instance::{AcquireError, SingleInstance};
use repodeck_platform::tray::{TrayAction, run_tray};

gpui_kit::actions!(ghs, [ScanShortcut, CheckShortcut]);

fn checked_map(items: Vec<CheckedItem>) -> HashMap<String, CheckedItem> {
    items
        .into_iter()
        .map(|item| (item.item.name.clone(), item))
        .collect()
}

/// Paleta v1 (docs/STYLEGUIDE.md) aplicada sobre o tema do GPUI Kit.
#[derive(Clone, Copy)]
struct Palette {
    background: Hsla,
    sunken: Hsla,
    surface1: Hsla,
    surface2: Hsla,
    surface3: Hsla,
    text1: Hsla,
    text2: Hsla,
    text3: Hsla,
    border: Hsla,
    border_subtle: Hsla,
    accent: Hsla,
    focus: Hsla,
    success_bg: Hsla,
    success_fg: Hsla,
    success_border: Hsla,
    warning_bg: Hsla,
    warning_fg: Hsla,
    warning_border: Hsla,
    danger_bg: Hsla,
    danger_fg: Hsla,
    info_bg: Hsla,
    info_fg: Hsla,
    info_border: Hsla,
    hover: Hsla,
    scrollbar_thumb: Hsla,
    scrollbar_thumb_hover: Hsla,
}

fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn color_alpha(hex: u32) -> Hsla {
    rgba(hex).into()
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                background: color(0x161616),
                sunken: color(0x080808),
                surface1: color(0x242424),
                surface2: color(0x2e2e2e),
                surface3: color(0x3a3a3a),
                text1: color(0xfafafa),
                text2: color(0xaeaeae),
                text3: color(0x999999),
                border: color_alpha(0xffffff1a),
                border_subtle: color_alpha(0xffffff14),
                accent: color(0x3b5cf6),
                focus: color(0xc3d4fd),
                success_bg: color(0x14361d),
                success_fg: color(0x6bd586),
                success_border: color_alpha(0x6bd58647),
                warning_bg: color(0x4b4025),
                warning_fg: color(0xf2cf76),
                warning_border: color_alpha(0xf2cf7647),
                danger_bg: color(0x461516),
                danger_fg: color(0xf17471),
                info_bg: color(0x1b2852),
                info_fg: color(0x7698fd),
                info_border: color_alpha(0x7698fd47),
                hover: color_alpha(0xffffff0f),
                scrollbar_thumb: color_alpha(0xffffff33),
                scrollbar_thumb_hover: color_alpha(0xffffff55),
            }
        } else {
            Self {
                background: color(0xffffff),
                sunken: color(0xfafafa),
                surface1: color(0xfafafa),
                surface2: color(0xf2f2f2),
                surface3: color(0xeeeeee),
                text1: color(0x161616),
                text2: color(0x5c5c5c),
                text3: color(0x6b6b6b),
                border: color_alpha(0x0000001a),
                border_subtle: color_alpha(0x00000014),
                accent: color(0x3b5cf6),
                focus: color(0x3250df),
                success_bg: color(0xe7f9ea),
                success_fg: color(0x1d783c),
                success_border: color_alpha(0x1d783c3d),
                warning_bg: color(0xfefaec),
                warning_fg: color(0x68552b),
                warning_border: color_alpha(0x68552b3d),
                danger_bg: color(0xfceceb),
                danger_fg: color(0xb82d35),
                info_bg: color(0xecf1fe),
                info_fg: color(0x2c47c8),
                info_border: color_alpha(0x2c47c83d),
                hover: color_alpha(0x0000000a),
                scrollbar_thumb: color_alpha(0x00000033),
                scrollbar_thumb_hover: color_alpha(0x00000055),
            }
        }
    }

    fn apply(self, cx: &mut App) {
        gpui_component::Theme::update(cx, |theme| {
            theme.colors.background = self.background;
            theme.colors.foreground = self.text1;
            theme.colors.muted_foreground = self.text2;
            theme.colors.border = self.border;
            theme.colors.group_box = self.surface1;
            theme.colors.group_box_foreground = self.text1;
            theme.colors.muted = self.surface2;
            theme.colors.secondary = self.surface2;
            theme.colors.secondary_hover = self.surface3;
            theme.colors.secondary_active = self.surface3;
            theme.colors.secondary_foreground = self.text1;
            theme.colors.accent = self.hover;
            theme.colors.accent_foreground = self.text1;
            theme.colors.primary = self.accent;
            theme.colors.primary_foreground = color(0xffffff);
            theme.colors.primary_hover = color(0x4c6cff);
            theme.colors.primary_active = color(0x2f4ed1);
            theme.colors.ring = self.focus;
            theme.colors.danger = self.danger_bg;
            theme.colors.danger_foreground = self.danger_fg;
            theme.colors.success = self.success_bg;
            theme.colors.success_foreground = self.success_fg;
            theme.colors.warning = self.warning_bg;
            theme.colors.warning_foreground = self.warning_fg;
            theme.colors.info = self.info_bg;
            theme.colors.info_foreground = self.info_fg;
            theme.colors.table = self.surface1;
            theme.colors.table_head = self.surface1;
            theme.colors.table_head_foreground = self.text2;
            theme.colors.table_row_border = self.border_subtle;
            theme.colors.table_hover = self.surface2;
            theme.colors.table_even = self.surface1;
            theme.colors.scrollbar = color_alpha(0x00000000);
            theme.colors.scrollbar_thumb = self.scrollbar_thumb;
            theme.colors.scrollbar_thumb_hover = self.scrollbar_thumb_hover;
            theme.colors.switch = self.surface3;
            theme.radius = px(6.);
            theme.radius_lg = px(12.);
        });
    }

    fn tone_colors(self, tone: NoticeTone) -> (Hsla, Hsla) {
        match tone {
            NoticeTone::Neutral => (self.text2, self.surface1),
            NoticeTone::Info => (self.info_fg, self.info_bg),
            NoticeTone::Success => (self.success_fg, self.success_bg),
            NoticeTone::Warning => (self.warning_fg, self.warning_bg),
            NoticeTone::Danger => (self.danger_fg, self.danger_bg),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoticeTone {
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

#[derive(Clone, Copy)]
enum StatTarget {
    Filter(Filter),
    Review,
}

struct StatSpec {
    id: &'static str,
    label: String,
    value: usize,
    hint: String,
    value_fg: Hsla,
    border: Hsla,
    active: bool,
    target: StatTarget,
}

const WHITE: Hsla = Hsla {
    h: 0.,
    s: 0.,
    l: 1.,
    a: 1.,
};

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
    Check,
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
                    .width(260.)
                    .sortable(),
                Column::new("branch", tr("app.table.branch")).width(110.),
                Column::new("artifact", tr("app.table.artifact")).width(110.),
                Column::new("local", tr("app.table.local")).width(85.),
                Column::new("remote", tr("app.table.remote")).width(85.),
                Column::new("status", tr("app.table.status")).width(160.),
                Column::new("actions", tr("app.table.actions")).width(150.),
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
                let initials: String = item
                    .name
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .size(px(24.))
                            .rounded_full()
                            .bg(theme.secondary)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Label::new(if initials.is_empty() {
                                    "R".to_string()
                                } else {
                                    initials
                                })
                                .text_size(px(10.))
                                .text_color(theme.muted_foreground),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .min_w_0()
                            .child(Label::new(item.name.clone()).text_size(px(13.)))
                            .child(
                                Label::new(sub)
                                    .text_size(px(11.))
                                    .text_color(theme.muted_foreground),
                            ),
                    )
                    .into_any_element()
            }
            1 => Tag::secondary()
                .small()
                .child(item.branch.clone())
                .into_any_element(),
            2 => Label::new(artifact_label(&item))
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .into_any_element(),
            3 => Label::new(short_sha(item.local_sha.as_deref()))
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .into_any_element(),
            4 => Label::new(short_sha(
                checked.as_ref().and_then(|c| c.remote_sha.as_deref()),
            ))
            .text_size(px(11.))
            .text_color(theme.muted_foreground)
            .into_any_element(),
            5 => {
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
                    .items_start()
                    .child(tag)
                    .child(
                        Label::new(detail)
                            .text_size(px(11.))
                            .text_color(theme.muted_foreground),
                    )
                    .into_any_element()
            }
            6 => {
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
                let sender_check = sender.clone();
                let sender_update = sender.clone();
                let sender_rollback = sender;
                let behind = checked.as_ref().is_some_and(|c| c.behind == Some(true));
                let mut actions = h_flex().gap_1().items_center();
                actions = actions.child(
                    Button::new(format!("row-check-{}", item.name))
                        .ghost()
                        .small()
                        .icon(IconName::RefreshCw)
                        .tooltip(tr("app.library.check_now"))
                        .accessibility_id(format!("row-check-{}", item.name))
                        .accessibility_label(format!("{} {}", tr("app.actions.check"), item.name))
                        .on_click(move |_, _, _| {
                            let _ = sender_check.send(TableAction::Check);
                        }),
                );
                let update_button = Button::new(format!("row-update-{}", item.name))
                    .small()
                    .icon(IconName::ArrowDown)
                    .tooltip(tr("app.actions.update"))
                    .accessibility_id(format!("row-update-{}", item.name))
                    .accessibility_label(format!("{} {}", tr("app.actions.update"), item.name))
                    .on_click(move |_, _, _| {
                        let _ = sender_update.send(TableAction::Update(name_update.clone()));
                    });
                actions = actions.child(if behind {
                    update_button.primary()
                } else {
                    update_button.ghost()
                });
                actions = actions.child(
                    Button::new(format!("row-rollback-{}", item.name))
                        .ghost()
                        .small()
                        .icon(IconName::Undo2)
                        .disabled(!can_rollback)
                        .tooltip(tr("app.actions.rollback"))
                        .accessibility_id(format!("row-rollback-{}", item.name))
                        .accessibility_label(format!(
                            "{} {}",
                            tr("app.actions.rollback"),
                            item.name
                        ))
                        .on_click(move |_, _, _| {
                            let _ =
                                sender_rollback.send(TableAction::Rollback(name_rollback.clone()));
                        }),
                );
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
            1 => item.branch.clone(),
            2 => artifact_label(item),
            3 => short_sha(item.local_sha.as_deref()),
            4 => short_sha(checked.and_then(|c| c.remote_sha.as_deref())),
            5 => status_kind(item, checked).label(),
            _ => String::new(),
        };
        Some(text.into())
    }
}

fn page_header(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    p: Palette,
) -> Div {
    v_flex()
        .gap_1()
        .pt_1()
        .child(Label::new(title).text_size(px(15.)).text_color(p.text1))
        .child(
            Label::new(description)
                .text_size(px(13.))
                .text_color(p.text2)
                .whitespace_normal(),
        )
}

fn section_heading(title: impl Into<SharedString>, action: impl IntoElement, p: Palette) -> Div {
    h_flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(Label::new(title).text_size(px(15.)).text_color(p.text1))
        .child(action)
}

fn setting_row(
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    control: impl IntoElement,
    p: Palette,
) -> impl IntoElement {
    h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap_6()
        .py_3()
        .border_b(px(1.))
        .border_color(p.border_subtle)
        .child(
            v_flex()
                .flex_1()
                .gap_1()
                .child(Label::new(title).text_size(px(13.)).text_color(p.text1))
                .child(
                    Label::new(body)
                        .text_size(px(12.))
                        .text_color(p.text2)
                        .whitespace_normal(),
                ),
        )
        .child(h_flex().flex_none().items_center().gap_2().child(control))
}
struct RepoDeckApp {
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
    path_scan_task: Option<Task<()>>,
    tray_task: Option<Task<()>>,
    busy: bool,
    status: String,
    status_tone: NoticeTone,
    confirm: Option<ConfirmAction>,
    table_state: Entity<TableState<LibraryTableDelegate>>,
    subscriptions: Vec<Subscription>,
    task: Option<Task<()>>,
    token_task: Option<Task<()>>,
    flag_task: Option<Task<()>>,
    action_task: Option<Task<()>>,
    progress_task: Option<Task<()>>,
    map_task: Option<Task<()>>,
}

impl RepoDeckApp {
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
            path_scan_task: None,
            tray_task: None,
            busy: false,
            status: tr("app.status.ready"),
            status_tone: NoticeTone::Info,
            confirm: None,
            table_state,
            subscriptions: Vec::new(),
            task: None,
            token_task: None,
            flag_task: None,
            action_task: None,
            progress_task: None,
            map_task: None,
        };
        window.focus(&app.focus_handle, cx);
        window.activate_window();

        let search_sub = cx.subscribe(&app.search_input, |this, _input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.search = this.search_input.read(cx).value().to_string();
                this.sync_table(cx);
                cx.notify();
            }
        });
        app.subscriptions.push(search_sub);

        let path_sub = cx.subscribe_in(
            &app.path_input,
            window,
            |this, _input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.run_scan(window, cx);
                    return;
                }
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let value = this.path_input.read(cx).value().trim().to_string();
                if value.is_empty() {
                    this.path_scan_task = None;
                    return;
                }
                if !looks_like_path(&value) {
                    this.path_scan_task = None;
                    this.status = tr("app.status.invalid_path");
                    this.status_tone = NoticeTone::Warning;
                    cx.notify();
                    return;
                }
                if !this.auto_scan || value == this.base_path {
                    return;
                }
                let runtime = this.runtime.clone();
                this.path_scan_task = Some(cx.spawn_in(window, async move |this, cx| {
                    let _ = runtime
                        .spawn(async move {
                            tokio::time::sleep(Duration::from_millis(900)).await;
                        })
                        .await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        if !this.auto_scan || this.busy {
                            return;
                        }
                        if this.path_input.read(cx).value().trim() == value {
                            this.run_scan(window, cx);
                        }
                    });
                }));
            },
        );
        app.subscriptions.push(path_sub);

        app.action_task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut rx = action_rx;
            while let Some(action) = rx.recv().await {
                let _ = this.update_in(cx, |this, window, cx| match action {
                    TableAction::Update(name) => {
                        if this.busy_guard(window, cx) {
                            return;
                        }
                        this.confirm = Some(ConfirmAction::Update(name));
                        cx.notify();
                    }
                    TableAction::Rollback(name) => {
                        if this.busy_guard(window, cx) {
                            return;
                        }
                        this.confirm = Some(ConfirmAction::Rollback(name));
                        cx.notify();
                    }
                    TableAction::Map(name) => this.open_map(name, window, cx),
                    TableAction::Check => this.run_check(window, cx),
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
                eprintln!("RepoDeck: bandeja indisponível: {err}");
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
        app.token_task = Some(cx.spawn(async move |this, cx| {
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
        if app.auto_scan && looks_like_path(&app.base_path) {
            app.run_scan(window, cx);
        }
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
        if let Err(err) = save_prefs(&prefs) {
            eprintln!("RepoDeck: falha ao salvar preferências: {err}");
        }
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
                        if this.view != AppView::Activity {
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
        self.status_tone = match kind {
            NotificationType::Error => NoticeTone::Danger,
            NotificationType::Warning => NoticeTone::Warning,
            NotificationType::Success => NoticeTone::Success,
            NotificationType::Info => NoticeTone::Info,
        };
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

    fn busy_guard(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.busy {
            self.show(window, cx, NotificationType::Warning, tr("app.status.busy"));
            true
        } else {
            false
        }
    }

    fn refresh_token_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy_guard(window, cx) {
            return;
        }
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.token_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move { service.token_status().await })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Ok(status) = result {
                    this.token_status = status;
                    let badge = token_badge(&this.token_status);
                    if badge.tone == TokenTone::Error {
                        window
                            .push_notification((NotificationType::Error, tr(badge.title_key)), cx);
                    }
                }
                cx.notify();
            });
        }));
    }

    fn focus_path_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.view = AppView::Library;
        self.log_task = None;
        self.path_scan_task = None;
        let handle = self.path_input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    fn close_map(&mut self, cx: &mut Context<Self>) {
        self.map_target = None;
        self.map_suggestions.clear();
        self.map_task = None;
        self.map_busy = false;
        cx.notify();
    }

    fn run_update_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy_guard(window, cx) {
            return;
        }
        let names = pending_update_names(&self.rows, &self.checked, self.filter, &self.search);
        if names.is_empty() {
            self.show(
                window,
                cx,
                NotificationType::Info,
                tr("app.status.no_pending"),
            );
            return;
        }
        let path = self.effective_path(cx);
        self.busy = true;
        self.status_tone = NoticeTone::Info;
        self.status = format!(
            "{} ({} repos)…",
            tr("app.library.update_pending"),
            names.len()
        );
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let mut succeeded = 0usize;
                    let mut failed = 0usize;
                    let mut last_error = String::new();
                    let mut succeeded_names = Vec::new();
                    for name in &names {
                        match service.update_artifact(&path, name).await {
                            Ok(_) => {
                                succeeded += 1;
                                succeeded_names.push(name.clone());
                            }
                            Err(err) => {
                                failed += 1;
                                last_error = err.to_string();
                            }
                        }
                    }
                    let check = service.check(&path).await;
                    let scan = service.scan(&path).await;
                    (succeeded, failed, last_error, succeeded_names, check, scan)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok((succeeded, failed, last_error, succeeded_names, check, scan)) => {
                        let rows = match scan {
                            Ok(scan) => scan.items,
                            Err(_) => this.rows.clone(),
                        };
                        let (checked, check_error) = match check {
                            Ok(response) => (checked_map(response.items), None),
                            Err(err) => {
                                let mut checked = this.checked.clone();
                                for name in &succeeded_names {
                                    checked.remove(name);
                                }
                                (checked, Some(err.to_string()))
                            }
                        };
                        this.apply_rows(rows, checked, cx);
                        if failed == 0 {
                            if let Some(err) = check_error {
                                this.show(
                                    window,
                                    cx,
                                    NotificationType::Warning,
                                    format!(
                                        "{succeeded} {}: {}: {err}",
                                        tr("app.status.batch_done"),
                                        tr("app.status.check_failed")
                                    ),
                                );
                            } else {
                                this.status =
                                    format!("{succeeded} {}.", tr("app.status.batch_done"));
                                this.status_tone = NoticeTone::Success;
                                window.push_notification(
                                    (
                                        NotificationType::Success,
                                        format!("{succeeded} {}.", tr("app.status.batch_done")),
                                    ),
                                    cx,
                                );
                            }
                        } else {
                            this.status = format!(
                                "{succeeded} {}, {failed} {}{}",
                                tr("app.status.batch_done"),
                                tr("app.status.batch_failed"),
                                if last_error.is_empty() {
                                    String::new()
                                } else {
                                    format!(": {last_error}")
                                }
                            );
                            this.status_tone = NoticeTone::Warning;
                            window.push_notification(
                                (
                                    NotificationType::Warning,
                                    format!(
                                        "{succeeded} {}, {failed} {}.",
                                        tr("app.status.batch_done"),
                                        tr("app.status.batch_failed")
                                    ),
                                ),
                                cx,
                            );
                        }
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                        this.status_tone = NoticeTone::Neutral;
                    }
                }
                cx.notify();
            });
        }));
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
        if self.busy_guard(window, cx) {
            return;
        }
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
        self.status_tone = NoticeTone::Info;
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        let path_clone = path.clone();
        let auto = self.auto_scan;
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let mut scan = service.scan(&path_clone).await?;
                    let check = if auto && !scan.items.is_empty() {
                        let outcome = service.check(&path_clone).await;
                        if outcome.is_ok()
                            && let Ok(fresh) = service.scan(&path_clone).await
                        {
                            scan = fresh;
                        }
                        Some(outcome)
                    } else {
                        None
                    };
                    Ok::<_, repodeck_domain::DomainError>((scan, check))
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
                        let (checked, check_error) = match check {
                            Some(Ok(response)) => (checked_map(response.items), None),
                            Some(Err(err)) => (HashMap::new(), Some(err.to_string())),
                            None => (HashMap::new(), None),
                        };
                        let count = scan.items.len();
                        this.apply_rows(scan.items, checked, cx);
                        if let Some(err) = check_error {
                            this.show(
                                window,
                                cx,
                                NotificationType::Warning,
                                format!(
                                    "{count} {} {}: {}: {err}",
                                    tr("app.status.items_suffix"),
                                    scan.path,
                                    tr("app.status.check_failed")
                                ),
                            );
                        } else {
                            this.status =
                                format!("{count} {} {}", tr("app.status.items_suffix"), scan.path);
                            this.status_tone = NoticeTone::Success;
                            window.push_notification(
                                (
                                    NotificationType::Success,
                                    format!("{}: {count} item(ns).", tr("app.status.scan_done")),
                                ),
                                cx,
                            );
                        }
                    }
                    Ok(Err(err)) => {
                        let fallback = this.base_path.clone();
                        if !fallback.is_empty() {
                            this.path_input.update(cx, |state, cx| {
                                state.set_value(fallback, window, cx);
                            });
                        }
                        let message = err.to_string();
                        this.status = message.clone();
                        this.status_tone = NoticeTone::Danger;
                        window.push_notification((NotificationType::Error, message), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                        this.status_tone = NoticeTone::Neutral;
                    }
                }
                cx.notify();
            });
        }));
    }

    fn run_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy_guard(window, cx) {
            return;
        }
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
        self.status_tone = NoticeTone::Info;
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let response = service.check(&path).await?;
                    let scan = service.scan(&path).await;
                    Ok::<_, repodeck_domain::DomainError>((response, scan))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok((response, scan))) => {
                        let count = response.items.len();
                        let errors = response.items.iter().filter(|i| i.error.is_some()).count();
                        let checked = checked_map(response.items);
                        let rows = match scan {
                            Ok(scan) => {
                                if this.base_path != scan.path {
                                    this.base_path = scan.path;
                                    this.zip_only = scan.zip_only;
                                    this.backup = scan.backup;
                                    this.persist_prefs();
                                }
                                scan.items
                            }
                            Err(_) => this.rows.clone(),
                        };
                        this.apply_rows(rows, checked, cx);
                        this.status = format!(
                            "{}: {count} repo(s), {errors} erro(s).",
                            tr("app.status.check_done")
                        );
                        if errors > 0 {
                            this.status_tone = NoticeTone::Warning;
                            window.push_notification(
                                (
                                    NotificationType::Warning,
                                    format!(
                                        "{}: {count} repo(s), {errors} erro(s).",
                                        tr("app.status.check_done")
                                    ),
                                ),
                                cx,
                            );
                        } else {
                            this.status_tone = NoticeTone::Success;
                            window.push_notification(
                                (
                                    NotificationType::Success,
                                    format!("{}: {count} repo(s).", tr("app.status.check_done")),
                                ),
                                cx,
                            );
                        }
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        this.status_tone = NoticeTone::Danger;
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                        this.status_tone = NoticeTone::Neutral;
                    }
                }
                cx.notify();
            });
        }));
    }

    fn run_update(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy_guard(window, cx) {
            return;
        }
        let path = self.effective_path(cx);
        self.busy = true;
        self.status = format!("{} {name}…", tr("app.status.updating"));
        self.status_tone = NoticeTone::Info;
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        let name_async = name.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let updated = service.update_artifact(&path, &name_async).await?;
                    let check = service.check(&path).await;
                    let scan = service.scan(&path).await;
                    Ok::<_, repodeck_domain::DomainError>((updated, check, scan))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok((updated, check, scan))) => {
                        let rows = match scan {
                            Ok(scan) => scan.items,
                            Err(_) => {
                                let mut rows = this.rows.clone();
                                if let Some(row) = rows.iter_mut().find(|row| row.name == name) {
                                    row.local_sha = Some(updated.remote_sha.clone());
                                    row.can_rollback = row.can_rollback || updated.backup.is_some();
                                }
                                rows
                            }
                        };
                        let (checked, check_error) = match check {
                            Ok(response) => (checked_map(response.items), None),
                            Err(err) => {
                                let mut checked = this.checked.clone();
                                checked.remove(&name);
                                (checked, Some(err.to_string()))
                            }
                        };
                        this.apply_rows(rows, checked, cx);
                        let short = short_sha(Some(&updated.remote_sha));
                        let message = format!("{name} {} {short}.", tr("app.status.update_done"));
                        if let Some(err) = check_error {
                            this.show(
                                window,
                                cx,
                                NotificationType::Warning,
                                format!("{message} {}: {err}", tr("app.status.check_failed")),
                            );
                        } else {
                            this.status = message;
                            this.status_tone = NoticeTone::Success;
                            window.push_notification(
                                (
                                    NotificationType::Success,
                                    format!("{name} {}.", tr("app.status.update_done")),
                                ),
                                cx,
                            );
                        }
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        this.status_tone = NoticeTone::Danger;
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                        this.status_tone = NoticeTone::Neutral;
                    }
                }
                cx.notify();
            });
        }));
    }

    fn run_rollback(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy_guard(window, cx) {
            return;
        }
        let path = self.effective_path(cx);
        self.busy = true;
        self.status = format!("{} {name}…", tr("app.status.rolling_back"));
        self.status_tone = NoticeTone::Info;
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        let name_async = name.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let rolled = service.rollback(&path, &name_async).await?;
                    let scan = service.scan(&path).await;
                    Ok::<_, repodeck_domain::DomainError>((rolled, scan))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok((_rolled, scan))) => {
                        let rows = scan
                            .map(|scan| scan.items)
                            .unwrap_or_else(|_| this.rows.clone());
                        let mut checked = this.checked.clone();
                        checked.remove(&name);
                        this.apply_rows(rows, checked, cx);
                        this.status = format!("{name} {}.", tr("app.status.rollback_done"));
                        this.status_tone = NoticeTone::Success;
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
                        this.status_tone = NoticeTone::Danger;
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                        this.status_tone = NoticeTone::Neutral;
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
        self.map_task = None;
        self.map_busy = false;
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
            self.map_task = None;
            self.map_busy = false;
            self.map_suggestions.clear();
            cx.notify();
            return;
        }
        self.map_busy = true;
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        let target = name.to_string();
        self.map_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move { service.suggest(&query).await })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.map_target.as_deref() != Some(target.as_str()) {
                    return;
                }
                this.map_busy = false;
                match result {
                    Ok(Ok(response)) if !response.items.is_empty() => {
                        this.map_suggestions = response.items;
                    }
                    Ok(Ok(_)) => {
                        this.map_suggestions.clear();
                        this.show(
                            window,
                            cx,
                            NotificationType::Info,
                            tr("app.status.no_suggestions"),
                        );
                    }
                    Ok(Err(err)) => {
                        this.map_suggestions.clear();
                        this.show(window, cx, NotificationType::Warning, err.to_string());
                    }
                    Err(_) => {
                        this.map_suggestions.clear();
                        this.status = tr("app.status.cancelled").to_string();
                        this.status_tone = NoticeTone::Neutral;
                    }
                }
                cx.notify();
            });
        }));
    }

    fn save_map(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy_guard(window, cx) {
            return;
        }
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
        let path = self.effective_path(cx);
        self.busy = true;
        self.status = format!("{} {name}…", tr("app.status.saving_map"));
        self.status_tone = NoticeTone::Info;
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
                    let mut scan = service.scan(&path).await?;
                    let check = if !scan.items.is_empty() {
                        let outcome = service.check(&path).await;
                        if outcome.is_ok()
                            && let Ok(fresh) = service.scan(&path).await
                        {
                            scan = fresh;
                        }
                        Some(outcome)
                    } else {
                        None
                    };
                    Ok::<_, repodeck_domain::DomainError>((scan, check))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok((scan, check))) => {
                        let (checked, check_error) = match check {
                            Some(Ok(response)) => (checked_map(response.items), None),
                            Some(Err(err)) => (HashMap::new(), Some(err.to_string())),
                            None => (HashMap::new(), None),
                        };
                        this.close_map(cx);
                        this.apply_rows(scan.items, checked, cx);
                        let message = format!("{name}: {}", tr("app.status.map_saved"));
                        if let Some(err) = check_error {
                            this.show(
                                window,
                                cx,
                                NotificationType::Warning,
                                format!("{message} {}: {err}", tr("app.status.check_failed")),
                            );
                        } else {
                            this.status = message;
                            this.status_tone = NoticeTone::Success;
                            window.push_notification(
                                (
                                    NotificationType::Success,
                                    format!("{name} {}.", tr("app.status.map_saved")),
                                ),
                                cx,
                            );
                        }
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        this.status_tone = NoticeTone::Danger;
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                        this.status_tone = NoticeTone::Neutral;
                    }
                }
                cx.notify();
            });
        }));
    }

    fn apply_flag(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        key: &'static str,
        value: bool,
    ) {
        if self.busy {
            self.show(window, cx, NotificationType::Warning, tr("app.status.busy"));
            return;
        }
        let path = self.effective_path(cx);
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
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.flag_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let outcome = if key == "zip_only" {
                        service.set_mode(&path, value)
                    } else {
                        service.set_backup(&path, value)
                    };
                    let scan = if outcome.is_ok() {
                        service.scan(&path).await.ok()
                    } else {
                        None
                    };
                    (outcome, scan)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok((Ok(flag), scan)) => {
                        if let Some(scan) = scan {
                            this.zip_only = scan.zip_only;
                            this.backup = scan.backup;
                            let checked = this.checked.clone();
                            this.apply_rows(scan.items, checked, cx);
                        } else {
                            if let Some(value) = flag.zip_only {
                                this.zip_only = value;
                            }
                            if let Some(value) = flag.backup {
                                this.backup = value;
                            }
                        }
                        this.show(
                            window,
                            cx,
                            NotificationType::Success,
                            tr("app.status.settings_saved"),
                        );
                    }
                    Ok((Err(err), _)) => {
                        this.show(window, cx, NotificationType::Error, err.to_string());
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                        this.status_tone = NoticeTone::Neutral;
                    }
                }
                cx.notify();
            });
        }));
    }

    fn save_token(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy_guard(window, cx) {
            return;
        }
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
        self.busy = true;
        self.status = tr("app.status.working").to_string();
        self.status_tone = NoticeTone::Info;
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.token_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let saved = service.set_token(&token).await?;
                    let status = service.token_status().await;
                    Ok::<_, repodeck_domain::DomainError>((saved, status))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok((_, status))) => {
                        this.token_status = status;
                        this.token_input.update(cx, |state, cx| {
                            state.set_value("", window, cx);
                        });
                        this.status = tr("app.status.token_saved");
                        this.status_tone = NoticeTone::Success;
                        window.push_notification(
                            (NotificationType::Success, tr("app.status.token_saved")),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        this.status_tone = NoticeTone::Danger;
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                        this.status_tone = NoticeTone::Neutral;
                    }
                }
                cx.notify();
            });
        }));
    }

    fn remove_token(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy_guard(window, cx) {
            return;
        }
        self.busy = true;
        self.status = tr("app.status.working").to_string();
        self.status_tone = NoticeTone::Info;
        cx.notify();
        let service = self.service.clone();
        let runtime = self.runtime.clone();
        self.token_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    service.delete_token().await?;
                    Ok::<_, repodeck_domain::DomainError>(service.token_status().await)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(status)) => {
                        this.token_status = status;
                        this.status = tr("app.status.token_removed");
                        this.status_tone = NoticeTone::Info;
                        window.push_notification(
                            (NotificationType::Success, tr("app.status.token_removed")),
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.status = err.to_string();
                        this.status_tone = NoticeTone::Danger;
                        window.push_notification((NotificationType::Error, err.to_string()), cx);
                    }
                    Err(_) => {
                        this.status = tr("app.status.cancelled").to_string();
                        this.status_tone = NoticeTone::Neutral;
                    }
                }
                cx.notify();
            });
        }));
    }

    fn render_topbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::new(self.dark);
        let counts = compute_counts(&self.rows, &self.checked);
        let badge = token_badge(&self.token_status);
        let token_tone = match badge.tone {
            TokenTone::Success => p.success_fg,
            TokenTone::Warning => p.warning_fg,
            TokenTone::Error => p.danger_fg,
        };
        let sync_tone = if self.busy { p.info_fg } else { p.success_fg };
        let sync_label = if self.busy {
            tr("app.sync.processing")
        } else {
            tr("app.sync.ready")
        };
        let theme_icon = if self.dark {
            IconName::Moon
        } else {
            IconName::Sun
        };
        let theme_title = if self.dark {
            tr("app.theme.light")
        } else {
            tr("app.theme.dark")
        };
        let theme_appearance = tr("app.theme.appearance");

        let nav_item = |id: &'static str,
                        label: String,
                        count: Option<usize>,
                        icon: IconName,
                        active: bool| {
            let fg = if active { p.text1 } else { p.text2 };
            let mut item = div()
                .id(id)
                .relative()
                .flex()
                .items_center()
                .gap_2()
                .h(px(30.))
                .px_3()
                .rounded(px(4.))
                .cursor_pointer()
                .text_color(fg)
                .accessibility_id(id)
                .aria_label(label.clone())
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .when(active, |el| el.bg(p.surface2))
                .hover(move |style| style.bg(p.surface2))
                .child(Icon::new(icon).size(px(16.)).text_color(fg))
                .child(Label::new(label).text_size(px(12.)).text_color(fg));
            if let Some(value) = count {
                item = item.child(
                    div()
                        .h(px(16.))
                        .min_w(px(18.))
                        .px_1()
                        .rounded_full()
                        .bg(p.surface3)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Label::new(value.to_string())
                                .text_size(px(11.))
                                .text_color(p.text2),
                        ),
                );
            }
            if active {
                item = item.child(
                    div()
                        .absolute()
                        .bottom(px(1.))
                        .left(px(12.))
                        .right(px(12.))
                        .h(px(2.))
                        .rounded_full()
                        .bg(p.accent),
                );
            }
            item
        };

        let switch_view = |view: AppView| {
            cx.listener(move |this: &mut Self, _, _, cx: &mut Context<Self>| {
                this.view = view;
                if view == AppView::Activity {
                    this.start_log_polling(cx);
                } else {
                    this.log_task = None;
                }
                cx.notify();
            })
        };

        let nav_library = nav_item(
            "nav-library",
            tr("app.nav.library"),
            Some(counts.all),
            IconName::LayoutDashboard,
            self.view == AppView::Library,
        )
        .on_click(switch_view(AppView::Library));
        let nav_add = nav_item(
            "nav-add-folder",
            tr("app.nav.add_folder"),
            None,
            IconName::FolderOpen,
            false,
        )
        .on_click(cx.listener(|this, _, window, cx| this.focus_path_input(window, cx)));
        let nav_activity = nav_item(
            "nav-activity",
            tr("app.nav.activity"),
            None,
            IconName::ChartPie,
            self.view == AppView::Activity,
        )
        .on_click(switch_view(AppView::Activity));
        let nav_settings = nav_item(
            "nav-settings",
            tr("app.nav.settings"),
            None,
            IconName::Settings,
            self.view == AppView::Settings,
        )
        .on_click(switch_view(AppView::Settings));
        let nav_theme = nav_item(
            "toggle-theme",
            theme_appearance.clone(),
            None,
            theme_icon,
            false,
        )
        .aria_label(format!("{theme_appearance} — {theme_title}"))
        .on_click(cx.listener(|this, _, window, cx| {
            this.dark = !this.dark;
            let mode = if this.dark {
                gpui_component::ThemeMode::Dark
            } else {
                gpui_component::ThemeMode::Light
            };
            gpui_component::Theme::change(mode, Some(window), cx);
            Palette::new(this.dark).apply(cx);
            this.persist_prefs();
            cx.notify();
        }));

        let brand_title = tr("app.brand");
        let github_title = tr("app.settings.github_title");
        let badge_title = tr(badge.title_key);
        let badge_detail = badge.detail.clone();
        let check_label = tr("app.actions.check");

        let brand = div()
            .id("brand-home")
            .flex()
            .items_center()
            .gap_3()
            .flex_shrink_0()
            .cursor_pointer()
            .accessibility_id("brand-home")
            .aria_label(brand_title.clone())
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(switch_view(AppView::Library))
            .child(
                div()
                    .w(px(24.))
                    .h(px(24.))
                    .rounded(px(4.))
                    .bg(p.accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::default()
                            .data(BRAND_MARK_SVG)
                            .size(px(15.))
                            .text_color(WHITE),
                    ),
            )
            .child(
                Label::new(brand_title)
                    .text_size(px(15.))
                    .text_color(p.text1),
            );

        let connection_card = div()
            .id("connection-card")
            .flex()
            .items_center()
            .gap_2()
            .h(px(30.))
            .px_3()
            .rounded(px(4.))
            .cursor_pointer()
            .accessibility_id("connection-card")
            .aria_label(format!("{github_title} — {badge_title} — {badge_detail}"))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .hover(move |style| style.bg(p.hover))
            .on_click(cx.listener(|this, _, window, cx| {
                this.refresh_token_status(window, cx);
            }))
            .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(token_tone))
            .child(
                v_flex()
                    .items_start()
                    .child(
                        Label::new(badge_title)
                            .text_size(px(12.))
                            .text_color(p.text1),
                    )
                    .child(
                        Label::new(badge_detail)
                            .text_size(px(10.))
                            .text_color(p.text3),
                    ),
            );

        let sync_state = h_flex()
            .h(px(30.))
            .px_3()
            .gap_2()
            .items_center()
            .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(sync_tone))
            .child(
                Label::new(sync_label)
                    .text_size(px(12.))
                    .text_color(p.text2),
            );

        let check_button = Button::new("header-check")
            .secondary()
            .small()
            .h(px(28.))
            .px(px(10.))
            .text_size(px(12.))
            .icon(IconName::RefreshCw)
            .label(check_label.clone())
            .tooltip(format!("{check_label} (C)"))
            .accessibility_id("header-check")
            .accessibility_label(check_label)
            .disabled(self.busy)
            .on_click(cx.listener(|this, _, window, cx| this.run_check(window, cx)));

        TitleBar::new()
            .h(px(48.))
            .px(px(16.))
            .bg(p.surface1)
            .border_b(px(1.))
            .border_color(p.border_subtle)
            .child(
                h_flex()
                    .w_full()
                    .h_full()
                    .items_center()
                    .gap_3()
                    .child(brand)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(nav_library)
                            .child(nav_add)
                            .child(nav_activity)
                            .child(nav_settings)
                            .child(nav_theme),
                    )
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .items_center()
                            .gap_3()
                            .child(connection_card)
                            .child(sync_state)
                            .child(check_button),
                    ),
            )
    }
    fn render_filter_bar(
        &self,
        counts: &repodeck_desktop::model::Counts,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = Palette::new(self.dark);
        let filter_button = |filter: Filter, label: String| {
            let active = self.filter == filter;
            let button = Button::new(format!("filter-{}", filter.as_str()))
                .small()
                .label(label.clone())
                .accessibility_id(format!("filter-{}", filter.as_str()))
                .accessibility_label(label);
            let button = if active {
                button.secondary()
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
                    .prefix(Icon::new(IconName::Search).small().text_color(p.text3))
                    .w(px(300.)),
            )
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .rounded(px(6.))
                    .p_1()
                    .bg(p.background)
                    .border_1()
                    .border_color(p.border_subtle)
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
                    )),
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
                            .on_click(cx.listener(|this, _, _, cx| this.close_map(cx))),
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
        let p = Palette::new(self.dark);
        let kind = status_kind(item, checked);
        let detail = status_detail(item, checked);
        let name_map = item.name.clone();
        let is_open = self.map_target.as_deref() == Some(item.name.as_str());
        let is_error = kind == StatusKind::Error;
        let initials: String = item
            .name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let hint = if is_error {
            detail
        } else if let Some(tried) = item.tried.as_ref().filter(|v| !v.is_empty()) {
            format!(
                "{} {}",
                tr("app.library.review_hint_tried"),
                tried.join(" · ")
            )
        } else if let Some(sug) = &item.suggested_repo {
            format!("{} {sug}", tr("app.library.review_hint_suggestion"))
        } else {
            tr("app.library.review_hint_none")
        };
        let hint_tone = if is_error { p.danger_fg } else { p.text2 };
        let hint_icon = if is_error {
            IconName::CircleAlert
        } else if item.suggested_repo.is_some() {
            IconName::Star
        } else {
            IconName::Search
        };
        let tag = match kind {
            StatusKind::Error => Tag::danger().small().child(kind.label()),
            StatusKind::Unmapped => Tag::warning().small().child(kind.label()),
            StatusKind::Behind => Tag::warning().small().child(kind.label()),
            StatusKind::Ready => Tag::success().small().child(kind.label()),
            StatusKind::Pending => Tag::secondary().small().child(kind.label()),
        };
        let action = if is_error {
            Button::new(format!("review-check-{}", item.name))
                .secondary()
                .small()
                .icon(IconName::RefreshCw)
                .label(tr("app.actions.check_row"))
                .accessibility_id(format!("review-check-{}", item.name))
                .accessibility_label(format!("{} {}", tr("app.actions.check_row"), item.name))
                .on_click(cx.listener(|this, _, window, cx| this.run_check(window, cx)))
                .into_any_element()
        } else {
            Button::new(format!("review-map-{}", item.name))
                .small()
                .icon(IconName::ChevronDown)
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
                        this.close_map(cx);
                    } else {
                        this.open_map(name_map.clone(), window, cx);
                    }
                }))
                .map(|button| {
                    if is_open {
                        button.secondary()
                    } else {
                        button.primary()
                    }
                })
                .into_any_element()
        };
        v_flex()
            .gap_2()
            .p_2()
            .rounded(px(4.))
            .bg(p.sunken)
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(
                        div()
                            .w(px(24.))
                            .h(px(24.))
                            .flex_none()
                            .rounded_full()
                            .bg(p.surface3)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Label::new(if initials.is_empty() {
                                    "R".to_string()
                                } else {
                                    initials
                                })
                                .text_size(px(10.))
                                .text_color(p.text2),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .flex_wrap()
                                    .child(
                                        Label::new(item.name.clone())
                                            .text_size(px(13.))
                                            .text_color(p.text1),
                                    )
                                    .child(
                                        Label::new(artifact_label(item))
                                            .text_size(px(11.))
                                            .text_color(p.text3),
                                    )
                                    .child(tag),
                            )
                            .child(
                                h_flex()
                                    .gap_1()
                                    .items_start()
                                    .child(Icon::new(hint_icon).small().text_color(hint_tone))
                                    .child(
                                        Label::new(hint)
                                            .text_size(px(12.))
                                            .text_color(hint_tone)
                                            .whitespace_normal(),
                                    ),
                            ),
                    )
                    .child(action),
            )
            .when(is_open, |el| el.child(self.render_map_form(&item.name, cx)))
    }
    fn render_library(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::new(self.dark);
        let counts = compute_counts(&self.rows, &self.checked);
        let review = review_rows(&self.rows, &self.checked, &self.search);
        let review_elements: Vec<AnyElement> = review
            .iter()
            .map(|item| {
                self.render_review_row(item, self.checked.get(&item.name), cx)
                    .into_any_element()
            })
            .collect();
        let filtered_count =
            visible_rows(&self.rows, &self.checked, self.filter, &self.search).len();
        let pending =
            pending_update_names(&self.rows, &self.checked, self.filter, &self.search).len();
        let last_check = format_last_check(latest_check(&self.rows).as_deref());
        let base_caption = if self.base_path.is_empty() {
            tr("app.library.path_none")
        } else {
            self.base_path.clone()
        };
        let path_title = tr("app.library.path_title");
        let check_now = tr("app.library.check_now");
        let update_pending_label = if pending > 0 {
            format!("{} ({pending})", tr("app.library.update_pending"))
        } else {
            tr("app.library.update_pending")
        };
        let no_backup = tr("app.library.no_backup");
        let library_title = tr("app.nav.library");
        let library_desc = tr("app.header.library_desc");

        let path_card = v_flex()
            .gap_3()
            .p_4()
            .rounded(px(8.))
            .border_1()
            .border_color(p.border_subtle)
            .bg(p.surface1)
            .child(section_heading(
                path_title,
                h_flex()
                    .gap_1()
                    .items_center()
                    .min_w_0()
                    .child(Icon::new(IconName::Folder).small().text_color(p.text3))
                    .child(
                        Label::new(base_caption)
                            .text_size(px(11.))
                            .text_color(p.text3),
                    ),
                p,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Input::new(&self.path_input)
                            .cleanable(true)
                            .aria_label(tr("app.path.placeholder"))
                            .accessibility_id("path-input")
                            .prefix(Icon::new(IconName::Folder).small().text_color(p.text3))
                            .flex_1(),
                    )
                    .child(
                        Button::new("scan")
                            .primary()
                            .icon(IconName::FolderOpen)
                            .label(tr("app.actions.scan"))
                            .accessibility_id("scan")
                            .accessibility_label(tr("app.actions.scan"))
                            .loading(self.busy)
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.run_scan(window, cx))),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(
                        Button::new("check-inline")
                            .secondary()
                            .small()
                            .icon(IconName::Check)
                            .label(check_now.clone())
                            .accessibility_id("check-inline")
                            .accessibility_label(check_now)
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_check(window, cx);
                            })),
                    )
                    .child(
                        Button::new("update-pending")
                            .small()
                            .icon(IconName::ArrowDown)
                            .label(update_pending_label.clone())
                            .accessibility_id("update-pending")
                            .accessibility_label(update_pending_label)
                            .disabled(self.busy || pending == 0)
                            .map(|button| {
                                if pending > 0 {
                                    button.primary()
                                } else {
                                    button.secondary()
                                }
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_update_pending(window, cx);
                            })),
                    )
                    .when(!self.backup, |el| {
                        el.child(
                            Tag::custom(p.warning_bg, p.warning_fg, p.warning_border)
                                .small()
                                .child(no_backup),
                        )
                    }),
            );

        let (status_fg, status_bg) = p.tone_colors(self.status_tone);
        let status_icon = match self.status_tone {
            NoticeTone::Success => IconName::CircleCheck,
            NoticeTone::Warning => IconName::TriangleAlert,
            NoticeTone::Danger => IconName::CircleX,
            NoticeTone::Neutral | NoticeTone::Info => IconName::Info,
        };
        let status_line = h_flex()
            .min_h(px(34.))
            .px_3()
            .py_2()
            .rounded(px(6.))
            .bg(status_bg)
            .gap_2()
            .items_center()
            .child(Icon::new(status_icon).small().text_color(status_fg))
            .child(
                Label::new(self.status.clone())
                    .text_size(px(12.))
                    .text_color(status_fg)
                    .whitespace_normal(),
            )
            .when_some(self.progress.clone(), |el, progress| {
                let percent = progress.percent.unwrap_or(0.0) as f32;
                let detail = match (progress.downloaded, progress.total) {
                    (downloaded, Some(total)) => format!(
                        "{} de {}",
                        format_size(Some(downloaded as f64)),
                        format_size(Some(total as f64))
                    ),
                    (downloaded, None) => format_size(Some(downloaded as f64)),
                };
                el.child(
                    h_flex()
                        .flex_1()
                        .max_w(px(260.))
                        .gap_2()
                        .items_center()
                        .child(
                            div().flex_1().child(
                                Progress::new("download-progress")
                                    .value(percent)
                                    .loading(progress.percent.is_none()),
                            ),
                        )
                        .child(Label::new(detail).text_size(px(11.)).text_color(status_fg)),
                )
            });

        let stat_specs = vec![
            StatSpec {
                id: "stat-all",
                label: tr("app.library.stat_total"),
                value: counts.all,
                hint: tr("app.library.stat_total_hint"),
                value_fg: p.text1,
                border: p.border_subtle,
                active: self.filter == Filter::All,
                target: StatTarget::Filter(Filter::All),
            },
            StatSpec {
                id: "stat-ready",
                label: tr("app.library.stat_ready"),
                value: counts.ready,
                hint: tr("app.library.stat_ready_hint"),
                value_fg: p.success_fg,
                border: p.success_border,
                active: self.filter == Filter::Ready,
                target: StatTarget::Filter(Filter::Ready),
            },
            StatSpec {
                id: "stat-behind",
                label: tr("app.library.stat_behind"),
                value: counts.behind,
                hint: tr("app.library.stat_behind_hint"),
                value_fg: p.warning_fg,
                border: p.warning_border,
                active: self.filter == Filter::Behind,
                target: StatTarget::Filter(Filter::Behind),
            },
            StatSpec {
                id: "stat-attention",
                label: tr("app.library.stat_attention"),
                value: counts.attention,
                hint: tr("app.library.stat_attention_hint"),
                value_fg: p.info_fg,
                border: p.info_border,
                active: false,
                target: StatTarget::Review,
            },
        ];
        let mut stat_cards = Vec::new();
        for StatSpec {
            id,
            label,
            value,
            hint,
            value_fg,
            border: tone_border,
            active,
            target,
        } in stat_specs
        {
            let card = div()
                .id(id)
                .flex()
                .flex_col()
                .items_start()
                .justify_between()
                .gap_1()
                .min_h(px(88.))
                .flex_1()
                .min_w(px(180.))
                .p_4()
                .rounded(px(8.))
                .border_1()
                .border_color(if active { p.focus } else { tone_border })
                .bg(if active { p.surface2 } else { p.surface1 })
                .cursor_pointer()
                .aria_label(format!("{label}: {value} — {hint}"))
                .aria_selected(active)
                .hover(move |style| style.bg(p.surface2))
                .on_click(cx.listener(move |this, _, window, cx| {
                    match target {
                        StatTarget::Filter(filter) => {
                            this.filter = filter;
                            this.persist_prefs();
                            this.sync_table(cx);
                        }
                        StatTarget::Review => {
                            this.filter = Filter::All;
                            this.search.clear();
                            this.search_input.update(cx, |state, cx| {
                                state.set_value("", window, cx);
                            });
                            this.persist_prefs();
                            this.sync_table(cx);
                        }
                    }
                    cx.notify();
                }))
                .child(Label::new(label).text_size(px(12.)).text_color(p.text2))
                .child(
                    Label::new(value.to_string())
                        .text_size(px(24.))
                        .text_color(value_fg),
                )
                .child(Label::new(hint).text_size(px(11.)).text_color(p.text3));
            stat_cards.push(card.into_any_element());
        }

        let review_card = v_flex()
            .gap_2()
            .p_4()
            .rounded(px(8.))
            .border_1()
            .border_color(p.border_subtle)
            .bg(p.surface1)
            .child(section_heading(
                tr("app.library.review_title"),
                Tag::secondary().small().child(review.len().to_string()),
                p,
            ))
            .child(
                div()
                    .id("review-scroll")
                    .max_h(px(420.))
                    .overflow_y_scrollbar()
                    .child(v_flex().gap_2().children(review_elements)),
            );

        let table_area = if self.rows.is_empty() {
            let (title, body, button_label) = if self.base_path.is_empty() {
                (
                    tr("app.library.empty_no_path_title"),
                    tr("app.library.empty_no_path_body"),
                    tr("app.library.select_folder"),
                )
            } else {
                (
                    tr("app.library.empty_rows_title"),
                    tr("app.library.empty_rows_body"),
                    tr("app.library.choose_other_folder"),
                )
            };
            v_flex()
                .h(px(300.))
                .w_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    Icon::new(IconName::Folder)
                        .size(px(28.))
                        .text_color(p.text3),
                )
                .child(Label::new(title).text_size(px(15.)).text_color(p.text1))
                .child(
                    Label::new(body)
                        .text_size(px(12.))
                        .text_color(p.text2)
                        .whitespace_normal(),
                )
                .child(
                    Button::new("empty-folder")
                        .primary()
                        .small()
                        .icon(IconName::FolderOpen)
                        .label(button_label)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.focus_path_input(window, cx);
                        })),
                )
                .into_any_element()
        } else if filtered_count == 0 {
            v_flex()
                .h(px(300.))
                .w_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    Icon::new(IconName::Search)
                        .size(px(28.))
                        .text_color(p.text3),
                )
                .child(
                    Label::new(tr("app.library.no_match_title"))
                        .text_size(px(15.))
                        .text_color(p.text1),
                )
                .child(
                    Label::new(tr("app.library.no_match_body"))
                        .text_size(px(12.))
                        .text_color(p.text2)
                        .whitespace_normal(),
                )
                .child(
                    Button::new("clear-filter")
                        .secondary()
                        .small()
                        .icon(IconName::Close)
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
                .h(px(420.))
                .w_full()
                .child(
                    DataTable::new(&self.table_state)
                        .accessibility_id("repo-table")
                        .accessibility_label(tr("app.table.accessibility")),
                )
                .into_any_element()
        };

        let collection_card = v_flex()
            .gap_3()
            .p_4()
            .rounded(px(8.))
            .border_1()
            .border_color(p.border_subtle)
            .bg(p.surface1)
            .child(section_heading(
                tr("app.library.collection_title"),
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Label::new(last_check)
                            .text_size(px(11.))
                            .text_color(p.text3),
                    )
                    .child(
                        Tag::secondary()
                            .small()
                            .child(format!("{filtered_count} de {}", counts.all)),
                    ),
                p,
            ))
            .child(self.render_filter_bar(&counts, cx))
            .child(div().h(px(1.)).w_full().bg(p.border_subtle))
            .child(table_area);

        v_flex()
            .id("library-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w_full()
                    .px_4()
                    .py_4()
                    .gap_4()
                    .child(page_header(library_title, library_desc, p))
                    .child(path_card)
                    .child(status_line)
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
                                .rounded(px(6.))
                                .border_1()
                                .border_color(p.warning_border)
                                .bg(p.warning_bg)
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(
                                            Label::new(title)
                                                .text_size(px(13.))
                                                .text_color(p.text1),
                                        )
                                        .child(
                                            Label::new(detail)
                                                .text_size(px(12.))
                                                .text_color(p.warning_fg)
                                                .whitespace_normal(),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .items_center()
                                        .child(
                                            Button::new("confirm-cancel")
                                                .secondary()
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
                                                .disabled(self.busy)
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
                    .child(h_flex().w_full().gap_3().children(stat_cards))
                    .when(!review.is_empty(), |el| el.child(review_card))
                    .child(collection_card),
            )
    }
    fn render_activity(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::new(self.dark);
        let body = if self.log_lines.is_empty() {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(
                    Label::new(tr("app.activity.empty"))
                        .text_size(px(12.))
                        .text_color(p.text2),
                )
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .rounded(px(4.))
                .bg(p.sunken)
                .overflow_hidden()
                .child(
                    v_virtual_list(
                        cx.entity().clone(),
                        "activity-log",
                        self.log_sizes.clone(),
                        |this, visible_range, _, _| {
                            let p = Palette::new(this.dark);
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
                                            Label::new(line).text_size(px(12.)).text_color(p.text2),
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
        let refresh_label = tr("app.activity.refresh_aria");
        let card = v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .p_4()
            .rounded(px(8.))
            .border_1()
            .border_color(p.border_subtle)
            .bg(p.surface1)
            .child(section_heading(
                tr("app.activity.log_title"),
                Button::new("refresh-log")
                    .ghost()
                    .small()
                    .icon(IconName::RefreshCw)
                    .tooltip(refresh_label.clone())
                    .accessibility_id("refresh-log")
                    .accessibility_label(refresh_label)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_log(cx))),
                p,
            ))
            .child(body);

        v_flex().flex_1().min_h_0().w_full().child(
            v_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .px_4()
                .py_4()
                .gap_4()
                .child(page_header(
                    tr("app.nav.activity"),
                    tr("app.header.activity_desc"),
                    p,
                ))
                .child(card),
        )
    }
    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::new(self.dark);
        let badge = token_badge(&self.token_status);
        let token_tag = match badge.tone {
            TokenTone::Success => Tag::success()
                .small()
                .child(tr("app.settings.token_connected"))
                .into_any_element(),
            TokenTone::Error => Tag::danger()
                .small()
                .child(tr("app.settings.token_invalid"))
                .into_any_element(),
            TokenTone::Warning => Tag::warning()
                .small()
                .child(tr("app.settings.token_none"))
                .into_any_element(),
        };
        let auto_tag = if self.auto_scan {
            Tag::success().small().child(tr("app.settings.auto_on"))
        } else {
            Tag::secondary().small().child(tr("app.settings.auto_off"))
        };
        let mode_tag = if self.zip_only {
            Tag::success().small().child(tr("app.settings.mode_on"))
        } else {
            Tag::secondary().small().child(tr("app.settings.mode_off"))
        };
        let backup_tag = if self.backup {
            Tag::success()
                .small()
                .child(tr("app.settings.backup_on_state"))
        } else {
            Tag::secondary()
                .small()
                .child(tr("app.settings.backup_off_state"))
        };
        let shortcuts_tag = if self.shortcuts {
            Tag::success()
                .small()
                .child(tr("app.settings.shortcuts_on"))
        } else {
            Tag::secondary()
                .small()
                .child(tr("app.settings.shortcuts_off"))
        };
        let github_title = tr("app.settings.github_title");

        v_flex()
            .id("settings-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w_full()
                    .px_4()
                    .py_4()
                    .gap_4()
                    .child(page_header(
                        tr("app.nav.settings"),
                        tr("app.header.settings_desc"),
                        p,
                    ))
                    .child(
                        v_flex()
                            .p_4()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(p.border_subtle)
                            .bg(p.surface1)
                            .child(setting_row(
                                tr("app.settings.auto_title"),
                                tr("app.settings.auto_body"),
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Switch::new("sw-auto")
                                            .disabled(self.busy)
                                            .checked(self.auto_scan)
                                            .accessibility_id("sw-auto")
                                            .accessibility_label(tr("app.settings.auto_title"))
                                            .on_change(cx.listener(|this, checked, window, cx| {
                                                this.auto_scan = *checked;
                                                this.persist_prefs();
                                                if this.auto_scan && !this.busy {
                                                    let value =
                                                        this.path_value(cx).trim().to_string();
                                                    if looks_like_path(&value)
                                                        && value != this.base_path
                                                    {
                                                        this.run_scan(window, cx);
                                                    }
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .child(auto_tag),
                                p,
                            ))
                            .child(setting_row(
                                tr("app.settings.mode_title"),
                                tr("app.settings.mode_body"),
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Switch::new("sw-mode")
                                            .disabled(self.busy)
                                            .checked(self.zip_only)
                                            .accessibility_id("sw-mode")
                                            .accessibility_label(tr("app.settings.mode_title"))
                                            .on_change(cx.listener(|this, checked, window, cx| {
                                                let value = *checked;
                                                this.apply_flag(window, cx, "zip_only", value);
                                            })),
                                    )
                                    .child(mode_tag),
                                p,
                            ))
                            .child(setting_row(
                                tr("app.settings.backup_title"),
                                tr("app.settings.backup_body"),
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Switch::new("sw-backup")
                                            .disabled(self.busy)
                                            .checked(self.backup)
                                            .accessibility_id("sw-backup")
                                            .accessibility_label(tr("app.settings.backup_title"))
                                            .on_change(cx.listener(|this, checked, window, cx| {
                                                let value = *checked;
                                                this.apply_flag(window, cx, "backup", value);
                                            })),
                                    )
                                    .child(backup_tag),
                                p,
                            ))
                            .child(setting_row(
                                tr("app.settings.shortcuts_title"),
                                tr("app.settings.shortcuts_body"),
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Switch::new("sw-shortcuts")
                                            .disabled(self.busy)
                                            .checked(self.shortcuts)
                                            .accessibility_id("sw-shortcuts")
                                            .accessibility_label(tr("app.settings.shortcuts_title"))
                                            .on_change(cx.listener(|this, checked, _, cx| {
                                                this.shortcuts = *checked;
                                                this.persist_prefs();
                                                cx.notify();
                                            })),
                                    )
                                    .child(shortcuts_tag),
                                p,
                            )),
                    )
                    .child(
                        v_flex()
                            .gap_3()
                            .p_4()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(p.border_subtle)
                            .bg(p.surface1)
                            .child(section_heading(github_title.clone(), token_tag, p))
                            .child(
                                Label::new(tr("app.settings.github_desc"))
                                    .text_size(px(12.))
                                    .text_color(p.text2)
                                    .whitespace_normal(),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        Input::new(&self.token_input)
                                            .cleanable(true)
                                            .aria_label(github_title)
                                            .accessibility_id("token-input")
                                            .prefix(
                                                Icon::new(IconName::Check)
                                                    .small()
                                                    .text_color(p.text3),
                                            )
                                            .flex_1(),
                                    )
                                    .child(
                                        Button::new("save-token")
                                            .primary()
                                            .icon(IconName::Check)
                                            .label(tr("app.settings.save_token"))
                                            .accessibility_id("save-token")
                                            .accessibility_label(tr("app.settings.save_token"))
                                            .disabled(self.busy)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_token(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("remove-token")
                                            .secondary()
                                            .icon(IconName::Close)
                                            .label(tr("app.actions.remove"))
                                            .accessibility_id("remove-token")
                                            .accessibility_label(tr("app.actions.remove"))
                                            .disabled(self.busy)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.remove_token(window, cx);
                                            })),
                                    ),
                            )
                            .child(
                                Label::new(tr("app.settings.token_footer"))
                                    .text_size(px(12.))
                                    .text_color(p.text2)
                                    .whitespace_normal(),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .items_start()
                            .p_4()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(p.border_subtle)
                            .bg(p.surface1)
                            .child(Icon::new(IconName::BookOpen).small().text_color(p.text3))
                            .child(
                                v_flex().flex_1().child(
                                    Label::new(tr("app.note.body"))
                                        .text_size(px(12.))
                                        .text_color(p.text2)
                                        .whitespace_normal(),
                                ),
                            ),
                    ),
            )
    }
}

impl Render for RepoDeckApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::new(self.dark);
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
            .bg(p.background)
            .text_color(p.text1)
            .child(
                div()
                    .absolute()
                    .size_0()
                    .overflow_hidden()
                    .child(LiveRegion::new("app-status", self.status.clone())),
            )
            .child(self.render_topbar(cx))
            .child(content)
    }
}

fn main() {
    let _instance = match SingleInstance::acquire_default() {
        Ok(guard) => guard,
        Err(AcquireError::AlreadyRunning) => {
            eprintln!("RepoDeck: já está em execução.");
            return;
        }
        Err(AcquireError::Io(err)) => {
            eprintln!("RepoDeck: falha ao adquirir lock de instância única: {err}");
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
        Palette::new(prefs.dark).apply(cx);
        let options = desktop_window_options();
        open_window(options, cx, |window, cx| {
            cx.new(|cx| RepoDeckApp::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
