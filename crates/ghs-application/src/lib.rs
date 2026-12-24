//! Casos de uso do GithubRepo-sync e portas (traits) para adapters.
#![forbid(unsafe_code)]

pub mod log;
pub mod ports;
pub mod progress;
pub mod service;

pub use log::LogBus;
pub use ports::{
    ArtifactUpdater, Discovery, GitHubClient, RollbackResult, SettingsStore, StateStore,
    UpdateArtifactResult,
};
pub use progress::ProgressBus;
pub use service::AppService;
