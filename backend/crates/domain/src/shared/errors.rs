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
    /// `(field, code)` pairs of a validation failure; empty for every other
    /// error.
    fields: Vec<(&'static str, &'static str)>,
    /// Named numeric parameters sent next to the code (for example the
    /// occupied seats of a capacity rejection); empty for almost every error.
    params: Vec<(&'static str, i64)>,
    #[source]
    source: Option<Box<dyn Error + Send + Sync>>,
}

impl AppError {
    pub fn new(kind: ErrorKind, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            code,
            message: message.into(),
            fields: Vec::new(),
            params: Vec::new(),
            source: None,
        }
    }

    /// Wraps an infrastructure failure, keeping the original as `source()`.
    pub fn internal(source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self {
            kind: ErrorKind::Internal,
            code: "internal_error",
            message: "Unexpected error".to_owned(),
            fields: Vec::new(),
            params: Vec::new(),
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

    /// One or more input fields are invalid. Every failing field is reported at
    /// once, as `(field, code)` pairs; the API sends them as `fields`.
    pub fn validation(fields: Vec<(&'static str, &'static str)>) -> Self {
        Self {
            fields,
            ..Self::new(
                ErrorKind::Invalid,
                "validation_failed",
                "One or more fields are invalid",
            )
        }
    }

    /// The operation needs a valid session and none was given.
    pub fn unauthorized() -> Self {
        Self::new(
            ErrorKind::Unauthorized,
            "unauthorized",
            "A valid session is required",
        )
    }

    /// The caller is known but may not do this.
    pub fn forbidden() -> Self {
        Self::new(
            ErrorKind::Forbidden,
            "forbidden",
            "This account may not do this",
        )
    }

    pub fn invalid_id(raw: &str) -> Self {
        Self::new(
            ErrorKind::Invalid,
            "invalid_id",
            format!("Invalid id: \"{raw}\""),
        )
    }

    /// Adds a named numeric parameter to the error body; kind, code and fields
    /// stay as they were.
    #[must_use]
    pub fn with_param(mut self, name: &'static str, value: i64) -> Self {
        self.params.push((name, value));
        self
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

    pub fn fields(&self) -> &[(&'static str, &'static str)] {
        &self.fields
    }

    pub fn params(&self) -> &[(&'static str, i64)] {
        &self.params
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
    fn validation_carries_every_field() {
        let err = AppError::validation(vec![("email", "invalid_email")]);
        assert_eq!(err.kind(), ErrorKind::Invalid);
        assert_eq!(err.code(), "validation_failed");
        assert_eq!(err.fields(), [("email", "invalid_email")]);
    }

    #[test]
    fn access_constructors_have_their_codes() {
        assert_eq!(AppError::unauthorized().kind(), ErrorKind::Unauthorized);
        assert_eq!(AppError::unauthorized().code(), "unauthorized");
        assert_eq!(AppError::forbidden().kind(), ErrorKind::Forbidden);
        assert_eq!(AppError::forbidden().code(), "forbidden");
        assert!(AppError::forbidden().fields().is_empty());
    }

    #[test]
    fn with_param_keeps_kind_code_and_fields() {
        let err = AppError::validation(vec![("capacity", "capacity_below_occupied")])
            .with_param("occupiedSeats", 3);
        assert_eq!(err.kind(), ErrorKind::Invalid);
        assert_eq!(err.code(), "validation_failed");
        assert_eq!(err.fields(), [("capacity", "capacity_below_occupied")]);
        assert_eq!(err.params(), [("occupiedSeats", 3)]);
        assert!(AppError::forbidden().params().is_empty());
    }

    #[test]
    fn internal_keeps_the_source() {
        let err = AppError::internal(std::io::Error::other("boom"));
        assert_eq!(err.kind(), ErrorKind::Internal);
        assert!(std::error::Error::source(&err).is_some());
    }
}
