use chrono::{DateTime, Utc};

use super::capacity_vo::Capacity;
use super::errors::EventError;
use super::event_details_vo::EventDetails;
use super::event_name_vo::EventName;
use super::event_status_vo::EventStatus;
use super::price_vo::Price;
use super::starts_at_vo::StartsAt;
use super::venue_vo::Venue;
use crate::account::UserId;
use crate::shared::id::{IdPrefix, PrefixedId};

pub type EventId = PrefixedId<Event>;

/// An event of one organizer. Only a published one is on sale; cancelling is
/// final.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    id: EventId,
    owner_id: UserId,
    details: EventDetails,
    status: EventStatus,
    cancelled_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl IdPrefix for Event {
    const PREFIX: &'static str = "evt_";
}

impl Event {
    /// Every event is born a draft.
    pub fn create(owner_id: UserId, details: EventDetails, now: DateTime<Utc>) -> Self {
        Self {
            id: EventId::generate(),
            owner_id,
            details,
            status: EventStatus::Draft,
            cancelled_at: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Rehydrates a stored event, without applying creation rules.
    pub const fn restore(
        id: EventId,
        owner_id: UserId,
        details: EventDetails,
        status: EventStatus,
        cancelled_at: Option<DateTime<Utc>>,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            owner_id,
            details,
            status,
            cancelled_at,
            created_at,
            updated_at,
        }
    }

    /// A cancelled event can no longer change.
    pub fn check_editable(&self) -> Result<(), EventError> {
        match self.status {
            EventStatus::Draft | EventStatus::Published => Ok(()),
            EventStatus::Cancelled => Err(EventError::Cancelled),
        }
    }

    /// Replaces what the organizer filled in; the status stays.
    pub fn edit(&mut self, details: EventDetails, now: DateTime<Utc>) -> Result<(), EventError> {
        self.check_editable()?;
        self.details = details;
        self.updated_at = now;
        Ok(())
    }

    /// Puts a draft on sale.
    pub fn publish(&mut self, now: DateTime<Utc>) -> Result<(), EventError> {
        match self.status {
            EventStatus::Draft => {
                self.status = EventStatus::Published;
                self.updated_at = now;
                Ok(())
            }
            EventStatus::Published => Err(EventError::AlreadyPublished),
            EventStatus::Cancelled => Err(EventError::Cancelled),
        }
    }

    /// Takes a published event off sale, for good.
    pub fn cancel(&mut self, now: DateTime<Utc>) -> Result<(), EventError> {
        match self.status {
            EventStatus::Published => {
                self.status = EventStatus::Cancelled;
                self.cancelled_at = Some(now);
                self.updated_at = now;
                Ok(())
            }
            EventStatus::Draft => Err(EventError::NotPublished),
            EventStatus::Cancelled => Err(EventError::Cancelled),
        }
    }

    pub fn is_owned_by(&self, user_id: UserId) -> bool {
        self.owner_id == user_id
    }

    pub fn is_published(&self) -> bool {
        self.status == EventStatus::Published
    }

    pub const fn id(&self) -> &EventId {
        &self.id
    }

    pub const fn owner_id(&self) -> UserId {
        self.owner_id
    }

    pub const fn name(&self) -> &EventName {
        self.details.name()
    }

    pub const fn starts_at(&self) -> StartsAt {
        self.details.starts_at()
    }

    pub const fn venue(&self) -> &Venue {
        self.details.venue()
    }

    pub const fn capacity(&self) -> Capacity {
        self.details.capacity()
    }

    /// The current price: what a purchase made now pays.
    pub const fn price(&self) -> Price {
        self.details.price()
    }

    pub const fn status(&self) -> EventStatus {
        self.status
    }

    pub const fn cancelled_at(&self) -> Option<DateTime<Utc>> {
        self.cancelled_at
    }

    pub const fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub const fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::super::event_details_vo::RawEventDetails;
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-03T12:00:00-03:00")
            .unwrap()
            .to_utc()
    }

    fn details(capacity: f64, price: &str) -> EventDetails {
        let raw = RawEventDetails::new(
            Some("Show da Banda X".to_owned()),
            Some("2030-12-05T21:00:00-03:00".to_owned()),
            Some("Bar do Centro".to_owned()),
            Some(capacity),
            Some(price.to_owned()),
        );
        EventDetails::create(raw, now()).unwrap()
    }

    fn draft() -> Event {
        Event::create(UserId::generate(), details(2.0, "100"), now())
    }

    fn published() -> Event {
        let mut event = draft();
        event.publish(now()).unwrap();
        event
    }

    fn cancelled() -> Event {
        let mut event = published();
        event.cancel(now()).unwrap();
        event
    }

    #[test]
    fn event_lifecycle_transitions() {
        let owner = UserId::generate();
        let mut event = Event::create(owner, details(2.0, "100"), now());
        assert_eq!(event.status(), EventStatus::Draft);
        assert_eq!(event.cancelled_at(), None);
        assert!(event.is_owned_by(owner));
        assert!(!event.is_owned_by(UserId::generate()));
        assert!(!event.is_published());

        let later = now() + TimeDelta::minutes(1);
        event.publish(later).unwrap();
        assert!(event.is_published());
        assert_eq!(event.updated_at(), later);

        let latest = later + TimeDelta::minutes(1);
        event.cancel(latest).unwrap();
        assert_eq!(event.status(), EventStatus::Cancelled);
        assert_eq!(event.cancelled_at(), Some(latest));
        assert_eq!(event.created_at(), now());
    }

    #[test]
    fn event_edit_keeps_the_status() {
        let mut event = published();

        event.edit(details(10.0, "150,00"), now()).unwrap();

        assert_eq!(event.status(), EventStatus::Published);
        assert_eq!(event.capacity().value(), 10);
        assert_eq!(event.price().cents(), 15_000);
    }

    #[test]
    fn event_rejects_invalid_transitions() {
        assert_eq!(draft().cancel(now()), Err(EventError::NotPublished));
        assert_eq!(
            published().publish(now()),
            Err(EventError::AlreadyPublished)
        );

        let mut event = cancelled();
        let before = event.clone();
        assert_eq!(event.publish(now()), Err(EventError::Cancelled));
        assert_eq!(event.cancel(now()), Err(EventError::Cancelled));
        assert_eq!(event.check_editable(), Err(EventError::Cancelled));
        assert_eq!(
            event.edit(details(10.0, "150"), now()),
            Err(EventError::Cancelled)
        );
        assert_eq!(event, before);
    }
}
