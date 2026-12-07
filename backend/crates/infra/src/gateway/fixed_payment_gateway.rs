use chrono::{DateTime, TimeDelta, Utc};
use domain::ticket::{CardNumber, PaymentDecision, PaymentGateway, ScheduledPayment};

/// Test fake: always the same answer, after the same delay.
pub struct FixedPaymentGateway {
    decision: PaymentDecision,
    after: TimeDelta,
}

impl FixedPaymentGateway {
    pub const fn new(decision: PaymentDecision, after: TimeDelta) -> Self {
        Self { decision, after }
    }
}

impl PaymentGateway for FixedPaymentGateway {
    fn schedule(&self, _card: &CardNumber, now: DateTime<Utc>) -> ScheduledPayment {
        ScheduledPayment {
            decision: self.decision,
            due_at: now + self.after,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_gateway_answers_the_same_for_every_card() {
        let gateway = FixedPaymentGateway::new(PaymentDecision::Approve, TimeDelta::seconds(3));
        let now = Utc::now();

        for number in ["4000000000000001", "4000000000009999"] {
            let card = CardNumber::create(number).unwrap();
            assert_eq!(
                gateway.schedule(&card, now),
                ScheduledPayment {
                    decision: PaymentDecision::Approve,
                    due_at: now + TimeDelta::seconds(3),
                }
            );
        }
    }
}
