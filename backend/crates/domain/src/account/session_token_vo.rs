use std::fmt;

use super::errors::AccountError;

/// Longest cookie value worth looking up; issued tokens are far shorter.
const MAX_TOKEN_BYTES: usize = 256;

/// The opaque secret carried by the session cookie. Never stored, never
/// printed: the system keeps only its [`SessionTokenHash`].
#[derive(Clone, PartialEq, Eq)]
pub struct SessionToken(String);

impl SessionToken {
    pub fn create(raw: &str) -> Result<Self, AccountError> {
        if raw.is_empty() || raw.len() > MAX_TOKEN_BYTES {
            return Err(AccountError::Unauthorized);
        }
        Ok(Self(raw.to_owned()))
    }

    /// The secret value, for the cookie and the hasher only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken(<redacted>)")
    }
}

/// What identifies a session at rest.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionTokenHash(String);

impl SessionTokenHash {
    pub fn create(hash: String) -> Result<Self, AccountError> {
        if hash.is_empty() {
            return Err(AccountError::InvalidStoredValue("token_hash"));
        }
        Ok(Self(hash))
    }

    /// For values produced by the token gateway or read from the database.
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

    #[test]
    fn empty_or_oversized_tokens_are_rejected() {
        assert!(SessionToken::create("").is_err());
        assert!(SessionToken::create(&"a".repeat(257)).is_err());
        assert!(SessionToken::create("abc").is_ok());
    }

    #[test]
    fn debug_output_hides_the_token() {
        let token = SessionToken::create("top-secret-token").unwrap();
        assert!(!format!("{token:?}").contains("top-secret-token"));
    }

    #[test]
    fn an_empty_token_hash_is_rejected() {
        assert!(SessionTokenHash::create(String::new()).is_err());
    }
}
