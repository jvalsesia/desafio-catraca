use chrono::{DateTime, Utc};

use super::card_last4_vo::CardLast4;
use super::payment_decision_vo::PaymentDecision;
use super::payment_gateway::ScheduledPayment;
use super::payment_outcome_vo::PaymentOutcome;
use super::ticket_entity::TicketId;

/// The gateway's answer for one ticket, decided at purchase time and applied
/// when it falls due. Only the last 4 digits of the card are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentAttempt {
    ticket_id: TicketId,
    card_last4: CardLast4,
    decision: PaymentDecision,
    due_at: DateTime<Utc>,
    applied_at: Option<DateTime<Utc>>,
    outcome: Option<PaymentOutcome>,
    created_at: DateTime<Utc>,
}

impl PaymentAttempt {
    pub const fn create(
        ticket_id: TicketId,
        card_last4: CardLast4,
        scheduled: ScheduledPayment,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            ticket_id,
            card_last4,
            decision: scheduled.decision,
            due_at: scheduled.due_at,
            applied_at: None,
            outcome: None,
            created_at: now,
        }
    }

    /// Rehydrates a stored attempt, without applying creation rules.
    pub const fn restore(
        ticket_id: TicketId,
        card_last4: CardLast4,
        decision: PaymentDecision,
        due_at: DateTime<Utc>,
        applied_at: Option<DateTime<Utc>>,
        outcome: Option<PaymentOutcome>,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            ticket_id,
            card_last4,
            decision,
            due_at,
            applied_at,
            outcome,
            created_at,
        }
    }

    /// Records what applying the answer did to the ticket.
    pub fn mark_applied(&mut self, outcome: PaymentOutcome, now: DateTime<Utc>) {
        self.outcome = Some(outcome);
        self.applied_at = Some(now);
    }

    pub const fn is_applied(&self) -> bool {
        self.applied_at.is_some()
    }

    pub const fn ticket_id(&self) -> &TicketId {
        &self.ticket_id
    }

    pub const fn card_last4(&self) -> &CardLast4 {
        &self.card_last4
    }

    pub const fn decision(&self) -> PaymentDecision {
        self.decision
    }

    pub const fn due_at(&self) -> DateTime<Utc> {
        self.due_at
    }

    pub const fn applied_at(&self) -> Option<DateTime<Utc>> {
        self.applied_at
    }

    pub const fn outcome(&self) -> Option<PaymentOutcome> {
        self.outcome
    }

    pub const fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-03T12:00:00-03:00")
            .unwrap()
            .to_utc()
    }

    fn attempt() -> PaymentAttempt {
        PaymentAttempt::create(
            TicketId::generate(),
            CardLast4::create("0001").unwrap(),
            ScheduledPayment {
                decision: PaymentDecision::Approve,
                due_at: now() + TimeDelta::seconds(3),
            },
            now(),
        )
    }

    #[test]
    fn payment_attempt_is_born_unapplied_with_the_scheduled_answer() {
        let attempt = attempt();

        assert!(!attempt.is_applied());
        assert_eq!(attempt.decision(), PaymentDecision::Approve);
        assert_eq!(attempt.due_at(), now() + TimeDelta::seconds(3));
        assert_eq!(attempt.card_last4().as_str(), "0001");
        assert_eq!(attempt.outcome(), None);
        assert_eq!(attempt.created_at(), now());
    }

    #[test]
    fn payment_attempt_mark_applied_records_outcome_and_time() {
        let mut attempt = attempt();
        let later = now() + TimeDelta::seconds(4);

        attempt.mark_applied(PaymentOutcome::Ignored, later);

        assert!(attempt.is_applied());
        assert_eq!(attempt.outcome(), Some(PaymentOutcome::Ignored));
        assert_eq!(attempt.applied_at(), Some(later));
    }
}
