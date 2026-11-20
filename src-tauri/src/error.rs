use serde::{Deserialize, Serialize};

/// 与 legacy/src/OpenCodeGoMonitor.Core/Models/GoUsageException.cs 的 GoUsageErrorKind 一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    Configuration,
    InvalidKey,
    Permission,
    NotSubscribed,
    RateLimited,
    Network,
    Server,
    Protocol,
}

/// 所有命令统一的错误类型。
///
/// 序列化后前端收到 `{ kind, message }`：中文文案只在 Rust 维护一份，
/// 前端只负责展示，避免两处文案漂移。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppError {
    pub kind: ErrorKind,
    pub message: String,
}

impl AppError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn configuration(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Configuration, message)
    }

    pub fn protocol(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Protocol, message)
    }

    pub fn network(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Network, message)
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.message)
    }
}

impl std::error::Error for AppError {}
