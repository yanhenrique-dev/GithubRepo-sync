use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use clap::Parser;
use repodeck_adapters::github::ReqwestGitHubClient;
use repodeck_adapters::scanner::FsDiscovery;
use repodeck_adapters::settings::FsSettings;
use repodeck_adapters::state::FsStateStore;
use repodeck_adapters::updater::FsArtifactUpdater;
use repodeck_application::ports::SettingsStore;
use repodeck_application::{AppService, LogBus, ProgressBus};
use repodeck_server::{ServerState, bind_addr, build_router};
use tokio::net::TcpListener;

#[derive(Parser, Debug)]
#[command(name = "repodeck-server", version, about = "Servidor HTTP do RepoDeck")]
struct Args {
    /// Sobrescreve REPODECK_HOST
    #[arg(long)]
    host: Option<String>,
    /// Sobrescreve REPODECK_PORT
    #[arg(long)]
    port: Option<u16>,
    /// Caminho do arquivo .env (padrão: .env do diretório atual)
    #[arg(long)]
    env_file: Option<PathBuf>,
}

struct CliSettings {
    inner: FsSettings,
    host_override: Option<String>,
    port_override: Option<u16>,
}

impl SettingsStore for CliSettings {
    fn github_token(&self) -> String {
        self.inner.github_token()
    }
    fn set_github_token(&self, token: &str) -> Result<(), repodeck_domain::errors::DomainError> {
        self.inner.set_github_token(token)
    }
    fn clear_github_token(&self) -> Result<(), repodeck_domain::errors::DomainError> {
        self.inner.clear_github_token()
    }
    fn allow_remote(&self) -> Result<bool, repodeck_domain::errors::DomainError> {
        self.inner.allow_remote()
    }
    fn remote_token(&self) -> String {
        self.inner.remote_token()
    }
    fn host(&self) -> String {
        self.host_override
            .clone()
            .unwrap_or_else(|| self.inner.host())
    }
    fn port(&self) -> Result<u16, repodeck_domain::errors::DomainError> {
        match self.port_override {
            Some(port) if !(1024..=65535).contains(&port) => {
                Err(repodeck_domain::errors::DomainError::BadRequest(format!(
                    "Porta fora de 1024-65535: {port}"
                )))
            }
            Some(port) => Ok(port),
            None => self.inner.port(),
        }
    }
    fn log_file(&self) -> Option<PathBuf> {
        self.inner.log_file()
    }
    fn validate(&self) -> Result<(), repodeck_domain::errors::DomainError> {
        self.inner.validate()?;
        self.port()?;
        Ok(())
    }
}

fn is_loopback_host(host: &str) -> bool {
    match host {
        "127.0.0.1" | "localhost" | "::1" => true,
        other => other
            .parse::<std::net::IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false),
    }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "repodeck=info,repodeck_server=info".into()),
        )
        .init();
    let args = Args::parse();
    let env_path = args
        .env_file
        .clone()
        .unwrap_or_else(FsSettings::default_path);
    let _ = dotenvy::from_path(&env_path);
    let settings: Arc<dyn SettingsStore> = Arc::new(CliSettings {
        inner: FsSettings::new(env_path),
        host_override: args.host,
        port_override: args.port,
    });
    if let Err(err) = settings.validate() {
        eprintln!("RepoDeck: {err}");
        std::process::exit(1);
    }
    let allow_remote = settings.allow_remote().unwrap_or(false);
    let host = settings.host();
    if !is_loopback_host(&host) && !allow_remote {
        eprintln!(
            "RepoDeck: Host remoto exige REPODECK_ALLOW_REMOTE=1 (ou GHREPOSYNC_ALLOW_REMOTE legado)"
        );
        std::process::exit(1);
    }
    let port = match settings.port() {
        Ok(port) => port,
        Err(err) => {
            eprintln!("RepoDeck: {err}");
            std::process::exit(1);
        }
    };
    let log = Arc::new(LogBus::new(300, settings.log_file()));
    let state_store = Arc::new(FsStateStore::new());
    let discovery = Arc::new(FsDiscovery::new(state_store.clone()));
    let env_override = |primary: &str, legacy: &str| {
        std::env::var(primary)
            .ok()
            .or_else(|| std::env::var(legacy).ok())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let api_base = env_override("REPODECK_GITHUB_API_BASE", "GHREPOSYNC_GITHUB_API_BASE");
    let codeload_base = env_override("REPODECK_CODELOAD_BASE", "GHREPOSYNC_CODELOAD_BASE");
    let github = Arc::new(match (api_base, codeload_base) {
        (Some(api), Some(codeload)) => {
            ReqwestGitHubClient::with_bases(settings.clone(), api, codeload)
        }
        (Some(api), None) => ReqwestGitHubClient::with_api_base(settings.clone(), api),
        _ => ReqwestGitHubClient::new(settings.clone()),
    });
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
        settings.clone(),
        progress,
        log,
        env!("CARGO_PKG_VERSION"),
    ));
    let server_state = Arc::new(ServerState::new(service, settings));
    let router = build_router(server_state);
    let bind_addr = bind_addr(&host, port);
    let listener = match TcpListener::bind(&bind_addr).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("RepoDeck: falha ao abrir {bind_addr}: {err}");
            std::process::exit(1);
        }
    };
    tracing::info!("RepoDeck server em http://{bind_addr}");
    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    if let Err(err) = axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await
    {
        eprintln!("RepoDeck: servidor encerrou com erro: {err}");
        std::process::exit(1);
    }
}
