use super::errors::EventError;

const MIN_CHARS: usize = 3;
const MAX_CHARS: usize = 200;

/// Where an event happens: trimmed, 3 to 200 characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Venue(String);

impl Venue {
    pub fn create(raw: &str) -> Result<Self, EventError> {
        // The database cannot store NUL, and nobody types one on purpose.
        let venue = raw.replace('\0', "").trim().to_owned();
        match venue.chars().count() {
            n if n < MIN_CHARS => Err(EventError::field("venue", "venue_too_short")),
            n if n > MAX_CHARS => Err(EventError::field("venue", "venue_too_long")),
            _ => Ok(Self(venue)),
        }
    }

    /// For rehydration from a trusted source (the database).
    pub fn from_trusted(value: String) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(raw: &str) -> &'static str {
        match Venue::create(raw) {
            Err(EventError::Validation(fields)) => fields[0].1,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn venue_trims_and_bounds_length() {
        assert_eq!(Venue::create(" Bar ").unwrap().as_str(), "Bar");
        assert_eq!(code("X"), "venue_too_short");
        assert_eq!(code("   "), "venue_too_short");
        assert!(Venue::create(&"a".repeat(200)).is_ok());
        assert_eq!(code(&"a".repeat(201)), "venue_too_long");
    }
}
