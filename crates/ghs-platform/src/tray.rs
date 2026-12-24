//! Bandeja do sistema: SNI nativo (KDE Plasma/freedesktop) via ksni no Linux.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    Quit,
}

#[cfg(target_os = "linux")]
mod linux {
    use super::TrayAction;
    use ksni::menu::{MenuItem, StandardItem};
    use ksni::{Tray, TrayMethods};
    use tokio::sync::mpsc::UnboundedSender;

    #[derive(Debug)]
    pub struct GithubRepoSyncTray {
        pub actions: UnboundedSender<TrayAction>,
    }

    impl Tray for GithubRepoSyncTray {
        fn id(&self) -> String {
            "githubreposync".into()
        }

        fn icon_name(&self) -> String {
            "githubreposync".into()
        }

        fn title(&self) -> String {
            "GithubRepo-sync".into()
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            vec![
                StandardItem {
                    label: "Abrir janela".into(),
                    icon_name: "window-new".into(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.actions.send(TrayAction::Open);
                    }),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem {
                    label: "Sair".into(),
                    icon_name: "application-exit".into(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.actions.send(TrayAction::Quit);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    /// Registra o item SNI e mantém o handle vivo para sempre (até o runtime
    /// ser encerrado). Retorna erro quando não há watcher/D-Bus disponível,
    /// permitindo o fallback sem bandeja.
    pub async fn run_tray(actions: UnboundedSender<TrayAction>) -> Result<(), String> {
        let tray = GithubRepoSyncTray { actions };
        let handle = tray.spawn().await.map_err(|e| e.to_string())?;
        let _keep = handle;
        std::future::pending::<()>().await;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub use linux::{GithubRepoSyncTray, run_tray};

#[cfg(not(target_os = "linux"))]
pub async fn run_tray(
    _actions: tokio::sync::mpsc::UnboundedSender<TrayAction>,
) -> Result<(), String> {
    Err("bandeja SNI disponível apenas no Linux nesta versão".into())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use ksni::Tray as _;

    #[test]
    fn tray_tem_identidade_e_acoes_abrir_sair() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let tray = GithubRepoSyncTray { actions: tx };
        assert_eq!(tray.id(), "githubreposync");
        assert_eq!(tray.title(), "GithubRepo-sync");
        assert_eq!(tray.icon_name(), "githubreposync");
        assert_eq!(tray.menu().len(), 3);
    }
}
