use chrono::{DateTime, Utc};

use super::capacity_vo::Capacity;
use super::errors::EventError;
use super::event_name_vo::EventName;
use super::price_vo::Price;
use super::starts_at_vo::StartsAt;
use super::venue_vo::Venue;

/// The five fields of an event as they arrived, before validation. A missing
/// member is reported with the field's own code.
#[derive(Debug, Clone)]
pub struct RawEventDetails {
    name: Option<String>,
    starts_at: Option<String>,
    venue: Option<String>,
    capacity: Option<f64>,
    price: Option<String>,
}

impl RawEventDetails {
    pub const fn new(
        name: Option<String>,
        starts_at: Option<String>,
        venue: Option<String>,
        capacity: Option<f64>,
        price: Option<String>,
    ) -> Self {
        Self {
            name,
            starts_at,
            venue,
            capacity,
            price,
        }
    }
}

/// What the organizer fills in: every field valid by construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDetails {
    name: EventName,
    starts_at: StartsAt,
    venue: Venue,
    capacity: Capacity,
    price: Price,
}

impl EventDetails {
    /// Checks every field before reporting, so that all the failures arrive at
    /// once. The start must be after `now`.
    pub fn create(raw: RawEventDetails, now: DateTime<Utc>) -> Result<Self, EventError> {
        let mut invalid = Vec::new();
        let name = checked(
            EventName::create(raw.name.as_deref().unwrap_or_default()),
            &mut invalid,
        )?;
        let starts_at = checked(
            StartsAt::create(raw.starts_at.as_deref().unwrap_or_default(), now),
            &mut invalid,
        )?;
        let venue = checked(
            Venue::create(raw.venue.as_deref().unwrap_or_default()),
            &mut invalid,
        )?;
        let capacity = checked(Capacity::create(raw.capacity), &mut invalid)?;
        let price = checked(Price::create(raw.price.as_deref()), &mut invalid)?;
        let (Some(name), Some(starts_at), Some(venue), Some(capacity), Some(price)) =
            (name, starts_at, venue, capacity, price)
        else {
            return Err(EventError::Validation(invalid));
        };
        Ok(Self {
            name,
            starts_at,
            venue,
            capacity,
            price,
        })
    }

    /// For rehydration from a trusted source (the database).
    pub const fn from_trusted(
        name: EventName,
        starts_at: StartsAt,
        venue: Venue,
        capacity: Capacity,
        price: Price,
    ) -> Self {
        Self {
            name,
            starts_at,
            venue,
            capacity,
            price,
        }
    }

    pub const fn name(&self) -> &EventName {
        &self.name
    }

    pub const fn starts_at(&self) -> StartsAt {
        self.starts_at
    }

    pub const fn venue(&self) -> &Venue {
        &self.venue
    }

    pub const fn capacity(&self) -> Capacity {
        self.capacity
    }

    pub const fn price(&self) -> Price {
        self.price
    }
}

/// Keeps a valid value, or collects the field errors of an invalid one.
fn checked<T>(
    result: Result<T, EventError>,
    invalid: &mut Vec<(&'static str, &'static str)>,
) -> Result<Option<T>, EventError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(EventError::Validation(fields)) => {
            invalid.extend(fields);
            Ok(None)
        }
        Err(other) => Err(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-03T12:00:00-03:00")
            .unwrap()
            .to_utc()
    }

    fn raw(
        name: &str,
        starts_at: &str,
        venue: &str,
        capacity: f64,
        price: &str,
    ) -> RawEventDetails {
        RawEventDetails::new(
            Some(name.to_owned()),
            Some(starts_at.to_owned()),
            Some(venue.to_owned()),
            Some(capacity),
            Some(price.to_owned()),
        )
    }

    #[test]
    fn event_details_keeps_every_valid_field() {
        let details = EventDetails::create(
            raw(
                " Show da Banda X ",
                "2030-12-05T21:00:00-03:00",
                "Bar do Centro",
                2.0,
                "100,00",
            ),
            now(),
        )
        .unwrap();

        assert_eq!(details.name().as_str(), "Show da Banda X");
        assert_eq!(details.venue().as_str(), "Bar do Centro");
        assert_eq!(details.capacity().value(), 2);
        assert_eq!(details.price().cents(), 10_000);
    }

    #[test]
    fn event_details_reports_every_field() {
        let err =
            EventDetails::create(raw("AB", "2020-01-01T10:00:00-03:00", "X", 0.0, "0"), now())
                .unwrap_err();

        assert_eq!(
            err,
            EventError::Validation(vec![
                ("name", "event_name_too_short"),
                ("startsAt", "starts_at_not_future"),
                ("venue", "venue_too_short"),
                ("capacity", "invalid_capacity"),
                ("price", "price_not_positive"),
            ])
        );
    }

    #[test]
    fn event_details_reports_missing_members() {
        let missing = RawEventDetails::new(None, None, None, None, None);

        let err = EventDetails::create(missing, now()).unwrap_err();

        assert_eq!(
            err,
            EventError::Validation(vec![
                ("name", "event_name_too_short"),
                ("startsAt", "invalid_starts_at"),
                ("venue", "venue_too_short"),
                ("capacity", "invalid_capacity"),
                ("price", "invalid_price"),
            ])
        );
    }
}
