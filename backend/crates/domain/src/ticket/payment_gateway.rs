use chrono::{DateTime, Utc};

use super::card_number_vo::CardNumber;
use super::payment_decision_vo::PaymentDecision;

/// The gateway's answer, known when the payment is scheduled: what it will
/// decide and when it will say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduledPayment {
    pub decision: PaymentDecision,
    pub due_at: DateTime<Utc>,
}

/// Port of the payment gateway. A purchase never waits for it: it only asks
/// when and how the payment will be answered.
pub trait PaymentGateway: Send + Sync {
    fn schedule(&self, card: &CardNumber, now: DateTime<Utc>) -> ScheduledPayment;
}
