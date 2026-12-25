use thiserror::Error;

/// Erro de domínio/aplicação. A camada HTTP é a única que traduz isto para
/// status HTTP + JSON `{"detail": ...}`.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DomainError {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    ScanInvalid(String),
    #[error("{0}")]
    CheckLimitExceeded(String),
    #[error("{0}")]
    UnmappedRepo(String),
    #[error("{0}")]
    RemoteTimeout(String),
    #[error("{0}")]
    RemoteBranchMissing(String),
    #[error("{0}")]
    RemoteFailed(String),
    #[error("{0}")]
    UpdateFailed(String),
    #[error("{message}")]
    RateLimited { message: String, retry_after: u64 },
    #[error("{0}")]
    InvalidToken(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Internal(String),
}

impl DomainError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest(message.into())
    }

    pub fn rate_limited(message: impl Into<String>, retry_after: u64) -> Self {
        Self::RateLimited {
            message: message.into(),
            retry_after,
        }
    }

    /// Status HTTP correspondente (mesma tabela da v1 Python).
    pub fn http_status(&self) -> u16 {
        match self {
            Self::BadRequest(_)
            | Self::ScanInvalid(_)
            | Self::CheckLimitExceeded(_)
            | Self::UnmappedRepo(_) => 400,
            Self::InvalidToken(_) | Self::Unauthorized(_) => 401,
            Self::Forbidden(_) => 403,
            Self::NotFound(_) => 404,
            Self::RateLimited { .. } => 429,
            Self::RemoteTimeout(_) => 504,
            Self::RemoteBranchMissing(_) | Self::RemoteFailed(_) | Self::UpdateFailed(_) => 502,
            Self::Io(_) | Self::Internal(_) => 500,
        }
    }

    pub fn retry_after(&self) -> Option<u64> {
        match self {
            Self::RateLimited { retry_after, .. } => Some(*retry_after),
            _ => None,
        }
    }
}

impl From<std::io::Error> for DomainError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

impl From<serde_json::Error> for DomainError {
    fn from(value: serde_json::Error) -> Self {
        Self::BadRequest(value.to_string())
    }
}
