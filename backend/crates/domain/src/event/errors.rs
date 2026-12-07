use crate::shared::errors::{AppError, ErrorKind};

/// Everything that can go wrong with an event.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EventError {
    /// One or more input fields are invalid, as `(field, code)` pairs.
    #[error("one or more fields are invalid")]
    Validation(Vec<(&'static str, &'static str)>),
    /// Unknown id, malformed id or another organizer's event: the caller cannot
    /// tell them apart.
    #[error("no such event")]
    NotFound,
    #[error("the event is cancelled and can no longer change")]
    Cancelled,
    #[error("the event is already published")]
    AlreadyPublished,
    #[error("only a published event can be cancelled")]
    NotPublished,
    /// A stored value no longer fits the model: a bug or a hand-edited row.
    #[error("invalid stored value: {0}")]
    InvalidStoredValue(&'static str),
}

impl EventError {
    /// A validation failure of a single field.
    pub fn field(field: &'static str, code: &'static str) -> Self {
        Self::Validation(vec![(field, code)])
    }
}

impl From<EventError> for AppError {
    fn from(err: EventError) -> Self {
        let message = err.to_string();
        match err {
            EventError::Validation(fields) => Self::validation(fields),
            EventError::NotFound => Self::new(ErrorKind::NotFound, "event_not_found", message),
            EventError::Cancelled => Self::new(ErrorKind::Conflict, "event_cancelled", message),
            EventError::AlreadyPublished => {
                Self::new(ErrorKind::Conflict, "event_already_published", message)
            }
            EventError::NotPublished => {
                Self::new(ErrorKind::Conflict, "event_not_published", message)
            }
            EventError::InvalidStoredValue(_) => Self::internal(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_variant_maps_to_its_kind_and_code() {
        let cases = [
            (
                EventError::field("name", "event_name_too_short"),
                ErrorKind::Invalid,
                "validation_failed",
            ),
            (EventError::NotFound, ErrorKind::NotFound, "event_not_found"),
            (
                EventError::Cancelled,
                ErrorKind::Conflict,
                "event_cancelled",
            ),
            (
                EventError::AlreadyPublished,
                ErrorKind::Conflict,
                "event_already_published",
            ),
            (
                EventError::NotPublished,
                ErrorKind::Conflict,
                "event_not_published",
            ),
            (
                EventError::InvalidStoredValue("status"),
                ErrorKind::Internal,
                "internal_error",
            ),
        ];
        for (error, kind, code) in cases {
            let app = AppError::from(error);
            assert_eq!(app.kind(), kind, "{code}");
            assert_eq!(app.code(), code);
        }
    }
}
