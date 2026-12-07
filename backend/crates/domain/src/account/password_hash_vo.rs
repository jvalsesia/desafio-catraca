use std::fmt;

use super::errors::AccountError;

/// The stored form of a password: a PHC string produced by the hasher.
#[derive(Clone, PartialEq, Eq)]
pub struct PasswordHash(String);

impl PasswordHash {
    pub fn create(phc: String) -> Result<Self, AccountError> {
        if phc.is_empty() {
            return Err(AccountError::InvalidStoredValue("password_hash"));
        }
        Ok(Self(phc))
    }

    /// For rehydration from a trusted source (the database).
    pub fn from_trusted(value: String) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PasswordHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PasswordHash(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_hash_is_rejected() {
        assert!(PasswordHash::create(String::new()).is_err());
    }

    #[test]
    fn debug_output_hides_the_value() {
        let hash = PasswordHash::create("$argon2id$secret".to_owned()).unwrap();
        assert!(!format!("{hash:?}").contains("secret"));
    }
}
