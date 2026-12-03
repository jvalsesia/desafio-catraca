use crate::shared::errors::{AppError, ErrorKind};

/// Everything that can go wrong with an account or its session.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AccountError {
    /// One or more input fields are invalid, as `(field, code)` pairs.
    #[error("one or more fields are invalid")]
    Validation(Vec<(&'static str, &'static str)>),
    #[error("the e-mail is already registered")]
    EmailTaken,
    /// Deliberately silent about which of the two did not match.
    #[error("e-mail or password does not match")]
    InvalidCredentials,
    #[error("a valid session is required")]
    Unauthorized,
    #[error("this account may not do this")]
    Forbidden,
    /// A stored value no longer fits the model: a bug or a hand-edited row.
    #[error("invalid stored value: {0}")]
    InvalidStoredValue(&'static str),
}

impl AccountError {
    /// A validation failure of a single field.
    pub fn field(field: &'static str, code: &'static str) -> Self {
        Self::Validation(vec![(field, code)])
    }
}

impl From<AccountError> for AppError {
    fn from(err: AccountError) -> Self {
        let message = err.to_string();
        match err {
            AccountError::Validation(fields) => Self::validation(fields),
            AccountError::EmailTaken => Self::new(ErrorKind::Conflict, "email_taken", message),
            AccountError::InvalidCredentials => {
                Self::new(ErrorKind::Unauthorized, "invalid_credentials", message)
            }
            AccountError::Unauthorized => Self::unauthorized(),
            AccountError::Forbidden => Self::forbidden(),
            AccountError::InvalidStoredValue(_) => Self::internal(message),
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
                AccountError::field("email", "invalid_email"),
                ErrorKind::Invalid,
                "validation_failed",
            ),
            (AccountError::EmailTaken, ErrorKind::Conflict, "email_taken"),
            (
                AccountError::InvalidCredentials,
                ErrorKind::Unauthorized,
                "invalid_credentials",
            ),
            (
                AccountError::Unauthorized,
                ErrorKind::Unauthorized,
                "unauthorized",
            ),
            (AccountError::Forbidden, ErrorKind::Forbidden, "forbidden"),
            (
                AccountError::InvalidStoredValue("role"),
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
