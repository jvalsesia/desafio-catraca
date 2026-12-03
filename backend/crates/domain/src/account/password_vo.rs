use std::fmt;

use super::errors::AccountError;

const MIN_CHARS: usize = 8;
const MAX_CHARS: usize = 72;

/// A plain password on its way to being hashed or verified: 8 to 72
/// characters, never trimmed, never stored and never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    pub fn create(raw: &str) -> Result<Self, AccountError> {
        match raw.chars().count() {
            n if n < MIN_CHARS => Err(AccountError::field("password", "password_too_short")),
            n if n > MAX_CHARS => Err(AccountError::field("password", "password_too_long")),
            _ => Ok(Self(raw.to_owned())),
        }
    }

    /// The plain value, for the hasher only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(raw: &str) -> &'static str {
        match Password::create(raw) {
            Err(AccountError::Validation(fields)) => fields[0].1,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn password_bounds_in_characters() {
        assert_eq!(code(&"a".repeat(7)), "password_too_short");
        assert!(Password::create(&"a".repeat(8)).is_ok());
        assert!(Password::create(&"a".repeat(72)).is_ok());
        assert_eq!(code(&"a".repeat(73)), "password_too_long");
        assert!(Password::create(&"ç".repeat(8)).is_ok());
        assert_eq!(code(&"ç".repeat(7)), "password_too_short");
    }

    #[test]
    fn password_is_not_trimmed() {
        assert_eq!(Password::create("  abcd  ").unwrap().expose(), "  abcd  ");
    }

    #[test]
    fn debug_output_hides_the_value() {
        let password = Password::create("segredo123").unwrap();
        assert!(!format!("{password:?}").contains("segredo123"));
    }
}
