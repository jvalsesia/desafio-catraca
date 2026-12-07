use super::errors::EventError;

const MIN_CHARS: usize = 3;
const MAX_CHARS: usize = 120;

/// Name of an event: trimmed, 3 to 120 characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventName(String);

impl EventName {
    pub fn create(raw: &str) -> Result<Self, EventError> {
        // The database cannot store NUL, and nobody types one on purpose.
        let name = raw.replace('\0', "").trim().to_owned();
        match name.chars().count() {
            n if n < MIN_CHARS => Err(EventError::field("name", "event_name_too_short")),
            n if n > MAX_CHARS => Err(EventError::field("name", "event_name_too_long")),
            _ => Ok(Self(name)),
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
        match EventName::create(raw) {
            Err(EventError::Validation(fields)) => fields[0].1,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn event_name_trims_and_bounds_length() {
        assert_eq!(EventName::create("  Show  ").unwrap().as_str(), "Show");
        assert_eq!(code("AB"), "event_name_too_short");
        assert_eq!(code("  AB  "), "event_name_too_short");
        assert_eq!(code("A\0\0B"), "event_name_too_short");
        assert!(EventName::create("ABC").is_ok());
        assert!(EventName::create(&"é".repeat(120)).is_ok());
        assert_eq!(code(&"é".repeat(121)), "event_name_too_long");
    }
}
