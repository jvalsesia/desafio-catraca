use super::errors::TicketError;

/// The last 4 digits of a card: the only card data that is ever stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLast4(String);

impl CardLast4 {
    pub fn create(raw: &str) -> Result<Self, TicketError> {
        if raw.len() == 4 && raw.bytes().all(|b| b.is_ascii_digit()) {
            Ok(Self(raw.to_owned()))
        } else {
            Err(TicketError::InvalidRequest)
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

    #[test]
    fn card_last4_requires_four_digits() {
        assert_eq!(CardLast4::create("0001").unwrap().as_str(), "0001");
        for raw in ["", "123", "12345", "12a4", "١٢٣٤"] {
            assert!(CardLast4::create(raw).is_err(), "{raw:?}");
        }
    }
}
