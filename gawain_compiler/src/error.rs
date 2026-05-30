use thiserror::Error;

#[derive(Debug, Error)]
pub enum GawainError {
    #[error("parse error at line {line}: {msg}")]
    Parse { line: usize, msg: String },

    #[error("type error: {0}")]
    Type(String),

    #[error("undefined identifier '{0}'")]
    UndefinedIdent(String),

    #[error("codegen error: {0}")]
    Codegen(String),

    #[error("real-time safety violation: {0}")]
    RtSafety(String),

    #[error("fmt error: {0}")]
    Fmt(#[from] std::fmt::Error),
}

pub type Result<T> = core::result::Result<T, GawainError>;

/// Thin wrapper over a nom error to add line-number context.
pub fn parse_err(input: &str, full_source: &str, msg: impl Into<String>) -> GawainError {
    let consumed = full_source.len().saturating_sub(input.len());
    let line = full_source[..consumed].lines().count().max(1);
    GawainError::Parse { line, msg: msg.into() }
}
