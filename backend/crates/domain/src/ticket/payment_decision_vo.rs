use super::errors::TicketError;

/// What the gateway will answer: approve or decline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentDecision {
    Approve,
    Decline,
}

impl PaymentDecision {
    /// Parses the stored value.
    pub fn create(raw: &str) -> Result<Self, TicketError> {
        match raw {
            "approve" => Ok(Self::Approve),
            "decline" => Ok(Self::Decline),
            _ => Err(TicketError::InvalidStoredValue("decision")),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Decline => "decline",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payment_decision_round_trips_through_its_string() {
        for decision in [PaymentDecision::Approve, PaymentDecision::Decline] {
            assert_eq!(
                PaymentDecision::create(decision.as_str()).unwrap(),
                decision
            );
        }
        assert!(PaymentDecision::create("maybe").is_err());
    }
}
