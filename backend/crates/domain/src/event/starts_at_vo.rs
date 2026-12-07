use chrono::{DateTime, FixedOffset, Utc};

use super::errors::EventError;

/// The product's time zone, `America/Sao_Paulo`: `-03:00`, without daylight
/// saving time since 2019.
const PRODUCT_OFFSET_SECONDS: i32 = -3 * 60 * 60;

/// When an event starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartsAt(DateTime<Utc>);

impl StartsAt {
    /// Parses an RFC 3339 date and time, offset included, that is strictly
    /// after `now`.
    pub fn create(raw: &str, now: DateTime<Utc>) -> Result<Self, EventError> {
        let instant = DateTime::parse_from_rfc3339(raw)
            .map_err(|_| EventError::field("startsAt", "invalid_starts_at"))?
            .to_utc();
        if instant <= now {
            return Err(EventError::field("startsAt", "starts_at_not_future"));
        }
        Ok(Self(instant))
    }

    /// For rehydration from a trusted source (the database).
    pub const fn from_trusted(instant: DateTime<Utc>) -> Self {
        Self(instant)
    }

    pub const fn instant(&self) -> DateTime<Utc> {
        self.0
    }

    /// The same instant on the product's clock (`-03:00`).
    pub fn local(&self) -> DateTime<FixedOffset> {
        match FixedOffset::east_opt(PRODUCT_OFFSET_SECONDS) {
            Some(offset) => self.0.with_timezone(&offset),
            // Unreachable: the offset is a constant within a day.
            None => self.0.fixed_offset(),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{SecondsFormat, TimeDelta};

    use super::*;

    fn at(raw: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(raw).unwrap().to_utc()
    }

    fn code(raw: &str, now: DateTime<Utc>) -> &'static str {
        match StartsAt::create(raw, now) {
            Err(EventError::Validation(fields)) => fields[0].1,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn starts_at_requires_offset_and_future() {
        let now = at("2026-12-03T12:00:00-03:00");

        let valid = StartsAt::create("2030-12-05T21:00:00-03:00", now).unwrap();

        assert_eq!(valid.instant(), at("2030-12-06T00:00:00Z"));
        assert_eq!(code("2030-12-05T21:00", now), "invalid_starts_at");
        assert_eq!(code("2030-12-05T21:00:00", now), "invalid_starts_at");
        assert_eq!(code("", now), "invalid_starts_at");
        assert_eq!(code("amanhã", now), "invalid_starts_at");
        assert_eq!(
            code(&now.to_rfc3339(), now),
            "starts_at_not_future",
            "now is not the future"
        );
        let before = (now - TimeDelta::seconds(1)).to_rfc3339();
        assert_eq!(code(&before, now), "starts_at_not_future");
    }

    #[test]
    fn starts_at_local_is_minus_three() {
        let starts_at = StartsAt::from_trusted(at("2030-12-06T00:00:00Z"));

        assert_eq!(
            starts_at
                .local()
                .to_rfc3339_opts(SecondsFormat::Secs, false),
            "2030-12-05T21:00:00-03:00"
        );
    }
}
