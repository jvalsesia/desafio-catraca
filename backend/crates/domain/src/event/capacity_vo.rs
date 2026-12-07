use super::errors::EventError;

const MAX_SEATS: i32 = 100_000;

/// How many seats an event has: a whole number from 1 to 100 000.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capacity(i32);

impl Capacity {
    /// Takes the number as it arrived, so that `2.5` is rejected here with the
    /// field's own code.
    pub fn create(raw: Option<f64>) -> Result<Self, EventError> {
        let invalid = || EventError::field("capacity", "invalid_capacity");
        let seats = raw.ok_or_else(invalid)?;
        if !seats.is_finite() || seats.fract() != 0.0 || seats < 1.0 {
            return Err(invalid());
        }
        if seats > f64::from(MAX_SEATS) {
            return Err(EventError::field("capacity", "capacity_too_large"));
        }
        Ok(Self(seats as i32))
    }

    /// For rehydration from a trusted source (the database).
    pub const fn from_trusted(value: i32) -> Self {
        Self(value)
    }

    pub const fn value(&self) -> i32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(raw: Option<f64>) -> &'static str {
        match Capacity::create(raw) {
            Err(EventError::Validation(fields)) => fields[0].1,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn capacity_requires_integral_in_range() {
        assert_eq!(Capacity::create(Some(2.0)).unwrap().value(), 2);
        assert_eq!(Capacity::create(Some(1.0)).unwrap().value(), 1);
        assert_eq!(Capacity::create(Some(100_000.0)).unwrap().value(), 100_000);
        for raw in [
            Some(2.5),
            Some(0.0),
            Some(-1.0),
            Some(f64::NAN),
            Some(f64::INFINITY),
            None,
        ] {
            assert_eq!(code(raw), "invalid_capacity", "{raw:?}");
        }
        assert_eq!(code(Some(100_001.0)), "capacity_too_large");
        assert_eq!(code(Some(1e20)), "capacity_too_large");
    }
}
