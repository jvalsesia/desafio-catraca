use super::errors::TicketError;

/// Where the purchase came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SalesChannel {
    Storefront,
    Partner,
}

impl SalesChannel {
    /// Parses the stored / wire value.
    pub fn create(raw: &str) -> Result<Self, TicketError> {
        match raw {
            "storefront" => Ok(Self::Storefront),
            "partner" => Ok(Self::Partner),
            _ => Err(TicketError::InvalidStoredValue("channel")),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Storefront => "storefront",
            Self::Partner => "partner",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sales_channel_round_trips_through_its_string() {
        for channel in [SalesChannel::Storefront, SalesChannel::Partner] {
            assert_eq!(SalesChannel::create(channel.as_str()).unwrap(), channel);
        }
        assert!(SalesChannel::create("web").is_err());
    }
}
