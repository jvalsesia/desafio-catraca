use super::errors::TicketError;

/// What applying a gateway answer did to the ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentOutcome {
    Confirmed,
    Declined,
    /// The ticket was no longer pending, so the answer changed nothing.
    Ignored,
}

impl PaymentOutcome {
    /// Parses the stored value.
    pub fn create(raw: &str) -> Result<Self, TicketError> {
        match raw {
            "confirmed" => Ok(Self::Confirmed),
            "declined" => Ok(Self::Declined),
            "ignored" => Ok(Self::Ignored),
            _ => Err(TicketError::InvalidStoredValue("outcome")),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Confirmed => "confirmed",
            Self::Declined => "declined",
            Self::Ignored => "ignored",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payment_outcome_round_trips_through_its_string() {
        for outcome in [
            PaymentOutcome::Confirmed,
            PaymentOutcome::Declined,
            PaymentOutcome::Ignored,
        ] {
            assert_eq!(PaymentOutcome::create(outcome.as_str()).unwrap(), outcome);
        }
        assert!(PaymentOutcome::create("applied").is_err());
    }
}
