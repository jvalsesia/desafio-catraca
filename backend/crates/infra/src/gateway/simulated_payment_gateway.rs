use chrono::{DateTime, TimeDelta, Utc};
use domain::ticket::{CardNumber, PaymentDecision, PaymentGateway, ScheduledPayment};

/// The built-in payment gateway: it decides by the last 4 digits of the card
/// and answers after a random delay.
///
/// | ending | answer  | delay       |
/// |--------|---------|-------------|
/// | `0001` | approve | 2 to 5 s    |
/// | `0002` | decline | 2 to 5 s    |
/// | `0003` | approve | 30 to 40 s  |
/// | `0004` | decline | 30 to 40 s  |
/// | other  | decline | 2 to 5 s    |
///
/// The delays can be scaled, which only tests do: production builds it with
/// [`new`](Self::new), at scale 1.
pub struct SimulatedPaymentGateway {
    time_scale: f64,
}

impl SimulatedPaymentGateway {
    pub const fn new() -> Self {
        Self { time_scale: 1.0 }
    }

    /// Multiplies every delay by `time_scale` (`0.1` makes 2 to 5 s into 0.2
    /// to 0.5 s).
    pub const fn with_time_scale(time_scale: f64) -> Self {
        Self { time_scale }
    }

    /// A uniform number in `[0, 1]` from the operating system's random source;
    /// the middle of the window if the source fails.
    fn unit_random() -> f64 {
        let mut bytes = [0_u8; 4];
        match getrandom::fill(&mut bytes) {
            Ok(()) => f64::from(u32::from_le_bytes(bytes)) / f64::from(u32::MAX),
            Err(_) => 0.5,
        }
    }
}

impl Default for SimulatedPaymentGateway {
    fn default() -> Self {
        Self::new()
    }
}

/// What the card ending decides and the window, in seconds, it is answered in.
const fn rule_for(last4: &str) -> (PaymentDecision, f64, f64) {
    match last4.as_bytes() {
        b"0001" => (PaymentDecision::Approve, 2.0, 5.0),
        b"0003" => (PaymentDecision::Approve, 30.0, 40.0),
        b"0004" => (PaymentDecision::Decline, 30.0, 40.0),
        _ => (PaymentDecision::Decline, 2.0, 5.0),
    }
}

impl PaymentGateway for SimulatedPaymentGateway {
    fn schedule(&self, card: &CardNumber, now: DateTime<Utc>) -> ScheduledPayment {
        let (decision, from, to) = rule_for(card.last4().as_str());
        let seconds = (from + (to - from) * Self::unit_random()) * self.time_scale;
        let delay = TimeDelta::microseconds((seconds * 1_000_000.0) as i64);
        ScheduledPayment {
            decision,
            due_at: now + delay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(last4: &str) -> CardNumber {
        CardNumber::create(&format!("400000000000{last4}")).unwrap()
    }

    fn seconds_until_due(gateway: &SimulatedPaymentGateway, last4: &str) -> (PaymentDecision, f64) {
        let now = Utc::now();
        let scheduled = gateway.schedule(&card(last4), now);
        let delay = (scheduled.due_at - now).num_microseconds().unwrap();
        (scheduled.decision, delay as f64 / 1_000_000.0)
    }

    #[test]
    fn simulated_gateway_follows_card_endings() {
        let gateway = SimulatedPaymentGateway::new();
        let table = [
            ("0001", PaymentDecision::Approve, 2.0, 5.0),
            ("0002", PaymentDecision::Decline, 2.0, 5.0),
            ("0003", PaymentDecision::Approve, 30.0, 40.0),
            ("0004", PaymentDecision::Decline, 30.0, 40.0),
            ("9999", PaymentDecision::Decline, 2.0, 5.0),
        ];
        for (last4, expected, from, to) in table {
            let mut seen = Vec::new();
            for _ in 0..200 {
                let (decision, delay) = seconds_until_due(&gateway, last4);
                assert_eq!(decision, expected, "{last4}");
                assert!((from..=to).contains(&delay), "{last4}: {delay}");
                seen.push(delay);
            }
            let (min, max) = seen
                .iter()
                .fold((f64::MAX, f64::MIN), |(lo, hi), d| (lo.min(*d), hi.max(*d)));
            assert!(max - min > (to - from) / 4.0, "{last4}: delays do not vary");
        }
    }

    #[test]
    fn simulated_gateway_scales_delays() {
        let gateway = SimulatedPaymentGateway::with_time_scale(0.1);
        for _ in 0..200 {
            let (decision, delay) = seconds_until_due(&gateway, "0003");
            assert_eq!(decision, PaymentDecision::Approve);
            assert!((3.0..=4.0).contains(&delay), "{delay}");
            let (_, quick) = seconds_until_due(&gateway, "0001");
            assert!((0.2..=0.5).contains(&quick), "{quick}");
        }
    }
}
