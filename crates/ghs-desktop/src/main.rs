//! GithubRepo-sync desktop — frontend nativo em GPUI Kit 1.1.0.
//!
//! M5/M6 em andamento: shell com Biblioteca, Atividade e Preferências ligado ao
//! backend Rust local (scan/check/update/rollback/token/config).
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
use ghs_domain::models::{CheckedItem, ScannedItem, TokenStatus};
use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    label::Label,
    notification::NotificationType,
    switch::Switch,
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

struct GithubRepoSyncApp {
    service: Arc<AppService>,
    runtime: Arc<tokio::runtime::Runtime>,
    view: AppView,
    dark: bool,
    path_input: Entity<InputState>,
    token_input: Entity<InputState>,
    base_path: String,
    rows: Vec<ScannedItem>,
    checked: HashMap<String, CheckedItem>,
    token_status: TokenStatus,
    auto_scan: bool,
    zip_only: bool,
    backup: bool,
    shortcuts: bool,
    busy: bool,
    status: String,
    confirm: Option<ConfirmAction>,
    task: Option<Task<()>>,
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
        let token_status = TokenStatus {
            configured: false,
            ..TokenStatus::default()
        };
        let path_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Cole o caminho da pasta de repositórios…")
        });
        let token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("ghp_… ou github_pat_…")
        });
        let mut app = Self {
            service,
            runtime,
            view: AppView::Library,
            dark: true,
            path_input,
            token_input,
            base_path: String::new(),
            rows: Vec::new(),
            checked: HashMap::new(),
            token_status,
            auto_scan: true,
            zip_only: false,
            backup: true,
            shortcuts: true,
            busy: false,
            status: "Pronto.".to_string(),
            confirm: None,
            task: None,
        };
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
                        this.rows = scan.items;
                        if let Some(check) = check {
                            this.checked = check
                                .items
                                .into_iter()
                                .map(|item| (item.item.name.clone(), item))
                                .collect();
                        } else {
                            this.checked.clear();
                        }
                        this.status =
                            format!("{} repositório(s) em {}", this.rows.len(), scan.path);
                        window.push_notification(
                            (
                                NotificationType::Success,
                                format!("Scan concluído: {} item(ns).", this.rows.len()),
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
        let path = if self.base_path.is_empty() {
            self.path_value(cx)
        } else {
            self.base_path.clone()
        };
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
                        this.checked = response
                            .items
                            .into_iter()
                            .map(|item| (item.item.name.clone(), item))
                            .collect();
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
        let path = if self.base_path.is_empty() {
            self.path_value(cx)
        } else {
            self.base_path.clone()
        };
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
                            this.checked = check
                                .items
                                .into_iter()
                                .map(|item| (item.item.name.clone(), item))
                                .collect();
                        }
                        this.status = format!(
                            "{name} atualizado para {}.",
                            &updated.remote_sha[..updated.remote_sha.len().min(7)]
                        );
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
        let path = if self.base_path.is_empty() {
            self.path_value(cx)
        } else {
            self.base_path.clone()
        };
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
                            this.rows = scan.items;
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

    fn apply_flag(&mut self, cx: &mut Context<Self>, key: &'static str, value: bool) {
        let path = if self.base_path.is_empty() {
            self.path_value(cx)
        } else {
            self.base_path.clone()
        };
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

    fn render_library(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let behind_count = self
            .checked
            .values()
            .filter(|item| item.behind == Some(true))
            .count();
        let ready_count = self
            .checked
            .values()
            .filter(|item| item.behind == Some(false))
            .count();
        let error_count = self
            .checked
            .values()
            .filter(|item| item.error.is_some())
            .count();
        let rows = if self.rows.is_empty() {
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
        } else {
            let mut list = v_flex().id("repo-list").gap_1().w_full();
            for item in &self.rows {
                let checked = self.checked.get(&item.name);
                let status = if let Some(checked) = checked {
                    if let Some(error) = &checked.error {
                        Tag::danger()
                            .small()
                            .child(format!("Erro: {error}"))
                            .into_any_element()
                    } else if checked.behind == Some(true) {
                        Tag::warning().small().child("Atualizar").into_any_element()
                    } else if checked.behind == Some(false) {
                        Tag::success().small().child("Em dia").into_any_element()
                    } else {
                        Tag::secondary()
                            .small()
                            .child("Aguardando")
                            .into_any_element()
                    }
                } else if !item.mapped {
                    Tag::warning().small().child("Sem dono").into_any_element()
                } else {
                    Tag::secondary()
                        .small()
                        .child("Não checado")
                        .into_any_element()
                };
                let name = item.name.clone();
                let name_update = item.name.clone();
                let name_rollback = item.name.clone();
                let mut metas: Vec<String> = Vec::new();
                metas.push(format!("branch {}", item.branch));
                if let Some(owner) = &item.owner
                    && let Some(repo) = &item.repo
                {
                    metas.push(format!("{owner}/{repo}"));
                }
                if let Some(sha) = checked.and_then(|c| c.remote_sha.as_deref()) {
                    metas.push(format!("remoto {}", &sha[..sha.len().min(7)]));
                }
                if let Some(sha) = &item.local_sha {
                    metas.push(format!("local {}", &sha[..sha.len().min(7)]));
                }
                let can_rollback = checked
                    .map(|c| c.item.can_rollback)
                    .unwrap_or(item.can_rollback);
                let row = h_flex()
                    .px_3()
                    .py_2()
                    .gap_3()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().group_box)
                    .child(
                        v_flex()
                            .gap_1()
                            .flex_1()
                            .child(Label::new(name.clone()))
                            .child(
                                Label::new(metas.join(" · "))
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .child(status)
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                Button::new(format!("check-{name}"))
                                    .ghost()
                                    .small()
                                    .label("Checar")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let _ = &name;
                                        this.run_check(window, cx);
                                    })),
                            )
                            .child(
                                Button::new(format!("update-{name_update}"))
                                    .primary()
                                    .small()
                                    .label("Atualizar")
                                    .on_click(cx.listener(move |this, _, _window, cx| {
                                        this.confirm =
                                            Some(ConfirmAction::Update(name_update.clone()));
                                        cx.notify();
                                    })),
                            )
                            .when(can_rollback, |el| {
                                el.child(
                                    Button::new(format!("rollback-{name_rollback}"))
                                        .warning()
                                        .small()
                                        .label("Reverter")
                                        .on_click(cx.listener(move |this, _, _window, cx| {
                                            this.confirm = Some(ConfirmAction::Rollback(
                                                name_rollback.clone(),
                                            ));
                                            cx.notify();
                                        })),
                                )
                            }),
                    );
                list = list.child(row);
            }
            div()
                .id("repo-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(list)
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
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(Tag::info().child(format!("Todos: {}", self.rows.len())))
                    .child(Tag::warning().child(format!("Atualizar: {behind_count}")))
                    .child(Tag::success().child(format!("Em dia: {ready_count}")))
                    .child(Tag::danger().child(format!("Erros: {error_count}")))
                    .when(!self.base_path.is_empty(), |el| {
                        el.child(
                            Label::new(self.base_path.clone())
                                .text_sm()
                                .text_color(cx.theme().muted_foreground),
                        )
                    }),
            )
            .child(rows)
    }

    fn render_activity(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = self.service.log_lines().lines;
        let mut log = v_flex().id("log-scroll").gap_1().w_full();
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
