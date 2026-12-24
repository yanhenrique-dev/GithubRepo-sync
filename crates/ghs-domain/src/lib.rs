//! Tipos, validação e regras puras do GithubRepo-sync.
//!
//! Sem Tokio, sem rede, sem filesystem: só o contrato e as regras que podem
//! ser testadas com #[test] comuns.
#![forbid(unsafe_code)]

pub mod errors;
pub mod models;
pub mod validation;

pub use errors::DomainError;

pub const SERVICE_NAME: &str = "GithubRepo-sync";
