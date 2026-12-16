use thiserror::Error;

/// Domain-level errors produced by validation, settings, QEMU detection, or runtime operations.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("validation error: {0}")]
    Validation(String),

    #[error("configuration persistence error: {0}")]
    Persistence(String),

    #[error("QEMU engine error: {0}")]
    Qemu(String),

    #[error("runtime management error: {0}")]
    Runtime(String),

    #[error("platform error: {0}")]
    Platform(String),
}

pub type CoreResult<T> = Result<T, CoreError>;
