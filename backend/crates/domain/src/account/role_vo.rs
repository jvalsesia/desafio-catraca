use super::errors::AccountError;

/// What an account may do. The set is closed: sign-up creates participants,
/// organizers come from the seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Participant,
    Organizer,
}

impl Role {
    /// Parses the stored / wire value.
    pub fn create(raw: &str) -> Result<Self, AccountError> {
        match raw {
            "participant" => Ok(Self::Participant),
            "organizer" => Ok(Self::Organizer),
            _ => Err(AccountError::InvalidStoredValue("role")),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Participant => "participant",
            Self::Organizer => "organizer",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_round_trips_through_its_string() {
        for role in [Role::Participant, Role::Organizer] {
            assert_eq!(Role::create(role.as_str()).unwrap(), role);
        }
    }

    #[test]
    fn unknown_role_is_rejected() {
        assert!(Role::create("admin").is_err());
        assert!(Role::create("Organizer").is_err());
    }
}
