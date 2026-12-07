use std::fmt;

use super::card_last4_vo::CardLast4;
use super::errors::TicketError;

const DIGITS: usize = 16;

/// A card number of exactly 16 digits.
///
/// It is never stored, never logged and has no `Display`; `Debug` shows only
/// the last 4 digits.
#[derive(Clone)]
pub struct CardNumber(String);

impl CardNumber {
    pub fn create(raw: &str) -> Result<Self, TicketError> {
        if raw.len() == DIGITS && raw.bytes().all(|b| b.is_ascii_digit()) {
            Ok(Self(raw.to_owned()))
        } else {
            Err(TicketError::InvalidRequest)
        }
    }

    pub fn last4(&self) -> CardLast4 {
        CardLast4::from_trusted(self.0[DIGITS - 4..].to_owned())
    }
}

impl fmt::Debug for CardNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CardNumber(****{})", &self.0[DIGITS - 4..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_number_requires_sixteen_digits() {
        for raw in [
            "123",
            "",
            "400000000000000",
            "40000000000000011",
            "400000000000000a",
            "4000 0000 0000 0001",
        ] {
            assert_eq!(
                CardNumber::create(raw).unwrap_err(),
                TicketError::InvalidRequest,
                "{raw:?}"
            );
        }
        let card = CardNumber::create("4000000000000001").unwrap();
        assert_eq!(card.last4().as_str(), "0001");
    }

    #[test]
    fn card_number_debug_is_masked() {
        let card = CardNumber::create("4000000000000001").unwrap();

        let shown = format!("{card:?}");

        assert!(!shown.contains("400000000000"), "{shown}");
        assert!(shown.contains("****0001"), "{shown}");
    }
}
