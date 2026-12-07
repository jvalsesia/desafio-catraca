use super::role_vo::Role;
use super::user_entity::UserId;
use crate::shared::errors::AppError;

/// The authenticated caller, as use cases receive it to decide authorization.
///
/// Anonymous callers have no actor. Ownership rules ("only the owner of this
/// event") belong to the use case that holds the queried state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actor {
    user_id: UserId,
    role: Role,
}

impl Actor {
    pub const fn create(user_id: UserId, role: Role) -> Self {
        Self { user_id, role }
    }

    pub const fn user_id(&self) -> UserId {
        self.user_id
    }

    pub const fn role(&self) -> Role {
        self.role
    }

    /// `Forbidden` (`forbidden`) unless the actor is an organizer.
    pub fn require_organizer(&self) -> Result<(), AppError> {
        self.require(Role::Organizer)
    }

    /// `Forbidden` (`forbidden`) unless the actor is a participant.
    pub fn require_participant(&self) -> Result<(), AppError> {
        self.require(Role::Participant)
    }

    fn require(&self, role: Role) -> Result<(), AppError> {
        if self.role == role {
            Ok(())
        } else {
            Err(AppError::forbidden())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::errors::ErrorKind;

    #[test]
    fn actor_require_organizer_rejects_participant() {
        let actor = Actor::create(UserId::generate(), Role::Participant);

        let err = actor.require_organizer().unwrap_err();

        assert_eq!(err.kind(), ErrorKind::Forbidden);
        assert_eq!(err.code(), "forbidden");
        assert!(actor.require_participant().is_ok());
    }

    #[test]
    fn actor_require_participant_rejects_organizer() {
        let actor = Actor::create(UserId::generate(), Role::Organizer);

        assert!(actor.require_organizer().is_ok());
        assert_eq!(actor.require_participant().unwrap_err().code(), "forbidden");
    }
}
