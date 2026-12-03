use std::error::Error;

/// Category of a failure. The HTTP layer maps each kind to one status code
/// (`infra/src/http/error.rs`); nothing else in the system knows about status
/// codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// An invariant of a single aggregate was violated, or the input is invalid.
    Invalid,
    NotFound,
    /// The request conflicts with current state.
    Conflict,
    Forbidden,
    Unauthorized,
    /// A dependency (the database, a gateway) is not answering.
    Unavailable,
    /// Infrastructure failure. Never shown to the caller.
    Internal,
}

/// The one error type that crosses layer boundaries.
///
/// `code` is the snake_case value of the API error envelope
/// `{"error":"<code>"}`. Features declare their own error enum in
/// `domain/<feature>/errors.rs` and convert it with
/// `impl From<FeatureError> for AppError`, so `?` does the rest.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct AppError {
    kind: ErrorKind,
    code: &'static str,
    message: String,
    #[source]
    source: Option<Box<dyn Error + Send + Sync>>,
}

impl AppError {
    pub fn new(kind: ErrorKind, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            code,
            message: message.into(),
            source: None,
        }
    }

    /// Wraps an infrastructure failure, keeping the original as `source()`.
    pub fn internal(source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self {
            kind: ErrorKind::Internal,
            code: "internal_error",
            message: "Unexpected error".to_owned(),
            source: Some(source.into()),
        }
    }

    /// A dependency did not answer in time.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Unavailable, "unavailable", message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::NotFound, "not_found", message)
    }

    pub fn invalid_id(raw: &str) -> Self {
        Self::new(
            ErrorKind::Invalid,
            "invalid_id",
            format!("Invalid id: \"{raw}\""),
        )
    }

    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    pub const fn code(&self) -> &'static str {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_has_snake_case_code() {
        let err = AppError::unavailable("database down");
        assert_eq!(err.kind(), ErrorKind::Unavailable);
        assert_eq!(err.code(), "unavailable");
    }

    #[test]
    fn internal_keeps_the_source() {
        let err = AppError::internal(std::io::Error::other("boom"));
        assert_eq!(err.kind(), ErrorKind::Internal);
        assert!(std::error::Error::source(&err).is_some());
    }
}
