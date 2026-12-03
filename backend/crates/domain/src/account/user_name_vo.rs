use super::errors::AccountError;

const MIN_CHARS: usize = 2;
const MAX_CHARS: usize = 100;

/// Display name: trimmed, 2 to 100 characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserName(String);

impl UserName {
    pub fn create(raw: &str) -> Result<Self, AccountError> {
        let name = raw.trim();
        match name.chars().count() {
            n if n < MIN_CHARS => Err(AccountError::field("name", "name_required")),
            n if n > MAX_CHARS => Err(AccountError::field("name", "name_too_long")),
            _ => Ok(Self(name.to_owned())),
        }
    }

    /// For rehydration from a trusted source (the database).
    pub fn from_trusted(value: String) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(raw: &str) -> &'static str {
        match UserName::create(raw) {
            Err(AccountError::Validation(fields)) => fields[0].1,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn user_name_trims_and_bounds_length() {
        assert_eq!(UserName::create(" Al ").unwrap().as_str(), "Al");
        assert_eq!(code("A"), "name_required");
        assert_eq!(code("   "), "name_required");
        assert!(UserName::create(&"a".repeat(100)).is_ok());
        assert_eq!(code(&"a".repeat(101)), "name_too_long");
    }

    #[test]
    fn user_name_counts_characters_not_bytes() {
        assert!(UserName::create(&"é".repeat(100)).is_ok());
        assert_eq!(code("é"), "name_required");
    }
}
