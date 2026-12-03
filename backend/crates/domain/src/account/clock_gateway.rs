use chrono::{DateTime, Utc};

/// The current time, behind a port so that expiry can be tested.
pub trait ClockGateway: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}
