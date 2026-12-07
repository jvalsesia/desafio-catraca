use super::errors::TicketError;

/// Where a ticket is: `pending` until the gateway answers, then `confirmed` or
/// `declined`; an event's cancellation turns `pending` into `cancelled` and
/// `confirmed` into `refunded`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketStatus {
    Pending,
    Confirmed,
    Declined,
    Cancelled,
    Refunded,
}

impl TicketStatus {
    /// Parses the stored / wire value.
    pub fn create(raw: &str) -> Result<Self, TicketError> {
        match raw {
            "pending" => Ok(Self::Pending),
            "confirmed" => Ok(Self::Confirmed),
            "declined" => Ok(Self::Declined),
            "cancelled" => Ok(Self::Cancelled),
            "refunded" => Ok(Self::Refunded),
            _ => Err(TicketError::InvalidStoredValue("status")),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Confirmed => "confirmed",
            Self::Declined => "declined",
            Self::Cancelled => "cancelled",
            Self::Refunded => "refunded",
        }
    }

    /// Whether a ticket in this status holds a seat (R05).
    pub const fn occupies_seat(self) -> bool {
        matches!(self, Self::Pending | Self::Confirmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [TicketStatus; 5] = [
        TicketStatus::Pending,
        TicketStatus::Confirmed,
        TicketStatus::Declined,
        TicketStatus::Cancelled,
        TicketStatus::Refunded,
    ];

    #[test]
    fn ticket_status_round_trips_through_its_string() {
        for status in ALL {
            assert_eq!(TicketStatus::create(status.as_str()).unwrap(), status);
        }
        assert!(TicketStatus::create("Pending").is_err());
    }

    #[test]
    fn only_pending_and_confirmed_occupy_a_seat() {
        let occupying: Vec<_> = ALL.into_iter().filter(|s| s.occupies_seat()).collect();
        assert_eq!(occupying, [TicketStatus::Pending, TicketStatus::Confirmed]);
    }
}
