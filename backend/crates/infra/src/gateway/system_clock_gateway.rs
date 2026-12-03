use chrono::{DateTime, Utc};
use domain::account::ClockGateway;

/// The host clock.
#[derive(Default)]
pub struct SystemClockGateway;

impl SystemClockGateway {
    pub fn new() -> Self {
        Self
    }
}

impl ClockGateway for SystemClockGateway {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}
