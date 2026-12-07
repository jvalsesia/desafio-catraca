use chrono::{DateTime, Utc};

use super::buyer_vo::Buyer;
use super::errors::TicketError;
use super::occupied_seats_vo::OccupiedSeats;
use super::payment_decision_vo::PaymentDecision;
use super::payment_outcome_vo::PaymentOutcome;
use super::purchase_vo::Purchase;
use super::ticket_code_vo::TicketCode;
use super::ticket_status_vo::TicketStatus;
use crate::event::Event;
use crate::shared::id::{IdPrefix, PrefixedId};

pub type TicketId = PrefixedId<Ticket>;

/// One ticket: one seat of one event, bought through one channel.
///
/// It is born `pending`. The gateway's answer moves it out of `pending` once
/// and only once, and the cancellation of its event settles it for good, so a
/// late answer can never undo a refund.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    id: TicketId,
    code: TicketCode,
    status: TicketStatus,
    purchase: Purchase,
    checked_in_at: Option<DateTime<Utc>>,
}

impl IdPrefix for Ticket {
    const PREFIX: &'static str = "tkt_";
}

impl Ticket {
    /// A purchase: the event must be published and have a free seat. The price
    /// is the event's price right now.
    pub fn create(
        event: &Event,
        occupied: &OccupiedSeats,
        buyer: Buyer,
        now: DateTime<Utc>,
    ) -> Result<Self, TicketError> {
        if !event.is_published() {
            return Err(TicketError::EventNotAvailable);
        }
        occupied.check_free_seat(event.capacity())?;
        Ok(Self {
            id: TicketId::generate(),
            code: TicketCode::generate(),
            status: TicketStatus::Pending,
            purchase: Purchase::create(event.id().clone(), buyer, event.price(), now),
            checked_in_at: None,
        })
    }

    /// Rehydrates a stored ticket, without applying creation rules.
    pub const fn restore(
        id: TicketId,
        code: TicketCode,
        status: TicketStatus,
        purchase: Purchase,
        checked_in_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            id,
            code,
            status,
            purchase,
            checked_in_at,
        }
    }

    /// Draws a new code, after the previous one turned out to be taken.
    pub fn reissue_code(&mut self) {
        self.code = TicketCode::generate();
    }

    /// Applies the gateway's answer. Only a `pending` ticket changes; for any
    /// other status the answer is `Ignored` and nothing happens.
    pub fn apply_payment(&mut self, decision: PaymentDecision) -> PaymentOutcome {
        if self.status != TicketStatus::Pending {
            return PaymentOutcome::Ignored;
        }
        match decision {
            PaymentDecision::Approve => {
                self.status = TicketStatus::Confirmed;
                PaymentOutcome::Confirmed
            }
            PaymentDecision::Decline => {
                self.status = TicketStatus::Declined;
                PaymentOutcome::Declined
            }
        }
    }

    /// The event was cancelled: `confirmed` becomes `refunded` and `pending`
    /// becomes `cancelled`. Returns whether the ticket changed.
    pub fn settle_for_cancelled_event(&mut self) -> bool {
        match self.status {
            TicketStatus::Confirmed => {
                self.status = TicketStatus::Refunded;
                true
            }
            TicketStatus::Pending => {
                self.status = TicketStatus::Cancelled;
                true
            }
            TicketStatus::Declined | TicketStatus::Cancelled | TicketStatus::Refunded => false,
        }
    }

    /// Marks the ticket as used. Only a `confirmed` ticket that has not been
    /// used yet can be.
    pub fn check_in(&mut self, now: DateTime<Utc>) -> Result<(), TicketError> {
        if self.status != TicketStatus::Confirmed {
            return Err(TicketError::NotConfirmed);
        }
        if self.checked_in_at.is_some() {
            return Err(TicketError::AlreadyCheckedIn);
        }
        self.checked_in_at = Some(now);
        Ok(())
    }

    /// Whether the ticket holds a seat (`pending` or `confirmed`).
    pub const fn occupies_seat(&self) -> bool {
        self.status.occupies_seat()
    }

    pub const fn id(&self) -> &TicketId {
        &self.id
    }

    pub const fn code(&self) -> &TicketCode {
        &self.code
    }

    pub const fn status(&self) -> TicketStatus {
        self.status
    }

    pub const fn purchase(&self) -> &Purchase {
        &self.purchase
    }

    pub const fn is_checked_in(&self) -> bool {
        self.checked_in_at.is_some()
    }

    pub const fn checked_in_at(&self) -> Option<DateTime<Utc>> {
        self.checked_in_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::UserId;
    use crate::event::{EventDetails, RawEventDetails};

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-03T12:00:00-03:00")
            .unwrap()
            .to_utc()
    }

    fn event(capacity: f64, publish: bool) -> Event {
        let raw = RawEventDetails::new(
            Some("Show da Banda X".to_owned()),
            Some("2030-12-05T21:00:00-03:00".to_owned()),
            Some("Bar do Centro".to_owned()),
            Some(capacity),
            Some("100,00".to_owned()),
        );
        let mut event = Event::create(
            UserId::generate(),
            EventDetails::create(raw, now()).unwrap(),
            now(),
        );
        if publish {
            event.publish(now()).unwrap();
        }
        event
    }

    fn buyer() -> Buyer {
        Buyer::Participant(UserId::generate())
    }

    fn pending() -> Ticket {
        Ticket::create(&event(2.0, true), &OccupiedSeats::none(), buyer(), now()).unwrap()
    }

    fn with_status(status: TicketStatus) -> Ticket {
        let mut ticket = pending();
        ticket.status = status;
        ticket
    }

    const ALL: [TicketStatus; 5] = [
        TicketStatus::Pending,
        TicketStatus::Confirmed,
        TicketStatus::Declined,
        TicketStatus::Cancelled,
        TicketStatus::Refunded,
    ];

    #[test]
    fn ticket_create_snapshots_price_and_starts_pending() {
        let event = event(2.0, true);

        let ticket = Ticket::create(&event, &OccupiedSeats::none(), buyer(), now()).unwrap();

        assert_eq!(ticket.status(), TicketStatus::Pending);
        assert_eq!(ticket.purchase().price_paid().cents(), 10_000);
        assert_eq!(ticket.purchase().event_id(), event.id());
        assert_eq!(ticket.purchase().created_at(), now());
        assert!(ticket.id().as_str().starts_with("tkt_"));
        assert_eq!(ticket.code().as_str().len(), 8);
        assert!(!ticket.is_checked_in());
        assert!(ticket.occupies_seat());
    }

    #[test]
    fn ticket_create_requires_published_event_and_seat() {
        let draft = event(2.0, false);
        let mut cancelled = event(2.0, true);
        cancelled.cancel(now()).unwrap();
        let full = OccupiedSeats::create(2).unwrap();

        for unavailable in [&draft, &cancelled] {
            assert_eq!(
                Ticket::create(unavailable, &OccupiedSeats::none(), buyer(), now()),
                Err(TicketError::EventNotAvailable)
            );
        }
        assert_eq!(
            Ticket::create(&event(2.0, true), &full, buyer(), now()),
            Err(TicketError::SoldOut)
        );
        // Availability is checked before seats.
        assert_eq!(
            Ticket::create(&draft, &full, buyer(), now()),
            Err(TicketError::EventNotAvailable)
        );
    }

    #[test]
    fn ticket_reissue_code_draws_another_code() {
        let mut ticket = pending();
        let before = ticket.code().clone();

        // 31^8 codes: a repeat in 20 draws would be a broken generator.
        let changed = (0..20).any(|_| {
            ticket.reissue_code();
            *ticket.code() != before
        });

        assert!(changed);
    }

    #[test]
    fn ticket_apply_payment_only_from_pending() {
        for status in ALL {
            for (decision, outcome, next) in [
                (
                    PaymentDecision::Approve,
                    PaymentOutcome::Confirmed,
                    TicketStatus::Confirmed,
                ),
                (
                    PaymentDecision::Decline,
                    PaymentOutcome::Declined,
                    TicketStatus::Declined,
                ),
            ] {
                let mut ticket = with_status(status);
                let got = ticket.apply_payment(decision);
                if status == TicketStatus::Pending {
                    assert_eq!(got, outcome);
                    assert_eq!(ticket.status(), next);
                } else {
                    assert_eq!(got, PaymentOutcome::Ignored, "{status:?}");
                    assert_eq!(ticket.status(), status);
                }
            }
        }
    }

    #[test]
    fn ticket_settle_for_cancelled_event() {
        for (status, expected, changed) in [
            (TicketStatus::Confirmed, TicketStatus::Refunded, true),
            (TicketStatus::Pending, TicketStatus::Cancelled, true),
            (TicketStatus::Declined, TicketStatus::Declined, false),
            (TicketStatus::Cancelled, TicketStatus::Cancelled, false),
            (TicketStatus::Refunded, TicketStatus::Refunded, false),
        ] {
            let mut ticket = with_status(status);
            assert_eq!(ticket.settle_for_cancelled_event(), changed, "{status:?}");
            assert_eq!(ticket.status(), expected);
        }
    }

    #[test]
    fn ticket_check_in_rules() {
        for status in ALL {
            let mut ticket = with_status(status);
            let result = ticket.check_in(now());
            if status == TicketStatus::Confirmed {
                assert_eq!(result, Ok(()));
                assert!(ticket.is_checked_in());
                assert_eq!(ticket.checked_in_at(), Some(now()));
                assert_eq!(ticket.check_in(now()), Err(TicketError::AlreadyCheckedIn));
            } else {
                assert_eq!(result, Err(TicketError::NotConfirmed), "{status:?}");
                assert!(!ticket.is_checked_in());
            }
        }
    }

    #[test]
    fn a_checked_in_ticket_keeps_its_mark_when_refunded() {
        let mut ticket = with_status(TicketStatus::Confirmed);
        ticket.check_in(now()).unwrap();

        assert!(ticket.settle_for_cancelled_event());

        assert_eq!(ticket.status(), TicketStatus::Refunded);
        assert!(ticket.is_checked_in());
        assert_eq!(ticket.check_in(now()), Err(TicketError::NotConfirmed));
    }
}
