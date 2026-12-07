use chrono::{DateTime, Utc};

use super::buyer_vo::Buyer;
use crate::event::{EventId, Price};

/// What was bought and by whom: the event, the buyer, the price paid at that
/// moment (a later price change never touches it) and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Purchase {
    event_id: EventId,
    buyer: Buyer,
    price_paid: Price,
    created_at: DateTime<Utc>,
}

impl Purchase {
    pub const fn create(
        event_id: EventId,
        buyer: Buyer,
        price_paid: Price,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            event_id,
            buyer,
            price_paid,
            created_at,
        }
    }

    pub const fn event_id(&self) -> &EventId {
        &self.event_id
    }

    pub const fn buyer(&self) -> &Buyer {
        &self.buyer
    }

    pub const fn price_paid(&self) -> Price {
        self.price_paid
    }

    pub const fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::UserId;

    #[test]
    fn purchase_keeps_what_it_was_given() {
        let event_id = EventId::generate();
        let buyer = Buyer::Participant(UserId::generate());
        let now = Utc::now();

        let purchase = Purchase::create(
            event_id.clone(),
            buyer.clone(),
            Price::from_trusted(10_000),
            now,
        );

        assert_eq!(purchase.event_id(), &event_id);
        assert_eq!(purchase.buyer(), &buyer);
        assert_eq!(purchase.price_paid().cents(), 10_000);
        assert_eq!(purchase.created_at(), now);
    }
}
