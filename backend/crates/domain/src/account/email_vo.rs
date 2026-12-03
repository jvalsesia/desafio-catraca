use super::errors::AccountError;

const MAX_CHARS: usize = 254;

/// E-mail address: trimmed and lowercased, so that uniqueness and login are
/// case-insensitive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Email(String);

impl Email {
    pub fn create(raw: &str) -> Result<Self, AccountError> {
        let email = raw.trim().to_lowercase();
        if email.chars().count() > MAX_CHARS || !has_address_shape(&email) {
            return Err(AccountError::field("email", "invalid_email"));
        }
        Ok(Self(email))
    }

    /// For rehydration from a trusted source (the database).
    pub fn from_trusted(value: String) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// `^[^@\s]+@[^@\s]+\.[^@\s]+$`: one `@`, no blanks, and a domain with a dot
/// that has something on both sides.
fn has_address_shape(email: &str) -> bool {
    if email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.contains('@')
        && domain
            .char_indices()
            .any(|(at, c)| c == '.' && at > 0 && at + 1 < domain.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_lowercases_and_validates() {
        assert_eq!(Email::create(" Ana@X.com ").unwrap().as_str(), "ana@x.com");
        assert_eq!(
            Email::create("ana").unwrap_err(),
            AccountError::field("email", "invalid_email")
        );
        let too_long = format!("{}@x.com", "a".repeat(249));
        assert_eq!(too_long.chars().count(), 255);
        assert!(Email::create(&too_long).is_err());
        assert!(Email::create(&too_long[1..]).is_ok());
    }

    #[test]
    fn email_rejects_malformed_addresses() {
        for raw in [
            "",
            "@x.com",
            "ana@",
            "ana@x",
            "ana@.com",
            "ana@x.",
            "ana@@x.com",
            "a na@x.com",
            "ana@x .com",
            "ana\0@x.com",
        ] {
            assert!(Email::create(raw).is_err(), "{raw:?}");
        }
    }

    #[test]
    fn email_accepts_subdomains_and_plus_tags() {
        for raw in ["a+tag@mail.example.com.br", "organizador.a@catraca.dev"] {
            assert!(Email::create(raw).is_ok(), "{raw}");
        }
    }
}
