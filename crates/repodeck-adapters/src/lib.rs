//! Adaptadores concretos (filesystem, HTTP, ZIP, .env) do RepoDeck.
#![forbid(unsafe_code)]

pub mod github;
mod locks;
pub mod scanner;
pub mod settings;
pub mod state;
pub mod updater;
pub mod zipmeta;
