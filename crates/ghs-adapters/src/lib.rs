//! Adaptadores concretos (filesystem, HTTP, ZIP, .env) do GithubRepo-sync.
#![forbid(unsafe_code)]

pub mod github;
pub mod scanner;
pub mod settings;
pub mod state;
pub mod updater;
pub mod zipmeta;
