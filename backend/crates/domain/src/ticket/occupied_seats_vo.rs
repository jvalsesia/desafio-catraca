use super::errors::TicketError;
use crate::event::{Capacity, EventStatus};

/// How many seats the `pending` and `confirmed` tickets of one event hold
/// (R05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OccupiedSeats(i64);

impl OccupiedSeats {
    /// A count from storage: never negative.
    pub fn create(value: i64) -> Result<Self, TicketError> {
        if value < 0 {
            return Err(TicketError::InvalidStoredValue("occupied_seats"));
        }
        Ok(Self(value))
    }

    /// An event that has no ticket yet.
    pub const fn none() -> Self {
        Self(0)
    }

    pub const fn value(&self) -> i64 {
        self.0
    }

    /// A purchase needs at least one free seat (R07).
    pub fn check_free_seat(&self, capacity: Capacity) -> Result<(), TicketError> {
        if self.0 < i64::from(capacity.value()) {
            Ok(())
        } else {
            Err(TicketError::SoldOut)
        }
    }

    /// A capacity may not drop below the seats in use (R03); equal is fine.
    pub fn check_capacity(&self, capacity: Capacity) -> Result<(), TicketError> {
        if self.0 <= i64::from(capacity.value()) {
            Ok(())
        } else {
            Err(TicketError::CapacityBelowOccupied { occupied: self.0 })
        }
    }

    /// Seats left to sell: capacity minus the occupied ones, and none for a
    /// cancelled event (R05).
    pub fn available(&self, capacity: Capacity, status: EventStatus) -> i64 {
        match status {
            EventStatus::Cancelled => 0,
            EventStatus::Draft | EventStatus::Published => {
                (i64::from(capacity.value()) - self.0).max(0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capacity(seats: f64) -> Capacity {
        Capacity::create(Some(seats)).unwrap()
    }

    fn occupied(seats: i64) -> OccupiedSeats {
        OccupiedSeats::create(seats).unwrap()
    }

    #[test]
    fn occupied_seats_rules() {
        let two = capacity(2.0);
        assert_eq!(occupied(0).check_free_seat(two), Ok(()));
        assert_eq!(occupied(1).check_free_seat(two), Ok(()));
        assert_eq!(occupied(2).check_free_seat(two), Err(TicketError::SoldOut));

        assert_eq!(occupied(0).available(two, EventStatus::Published), 2);
        assert_eq!(occupied(1).available(two, EventStatus::Published), 1);
        assert_eq!(occupied(2).available(two, EventStatus::Published), 0);
        assert_eq!(occupied(1).available(two, EventStatus::Cancelled), 0);

        assert_eq!(
            occupied(2).check_capacity(capacity(1.0)),
            Err(TicketError::CapacityBelowOccupied { occupied: 2 })
        );
        assert_eq!(occupied(2).check_capacity(two), Ok(()));
        assert_eq!(occupied(2).check_capacity(capacity(3.0)), Ok(()));
    }

    #[test]
    fn occupied_seats_are_never_negative() {
        assert!(OccupiedSeats::create(-1).is_err());
        assert_eq!(OccupiedSeats::none().value(), 0);
    }
}
