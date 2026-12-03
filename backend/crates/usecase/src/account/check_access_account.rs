use std::str::FromStr;

use domain::account::{AccountError, Actor};
use domain::shared::errors::AppError;

/// A part of the product reserved to one role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessArea {
    Organizer,
    Participant,
}

impl FromStr for AccessArea {
    type Err = AppError;

    /// An area that does not exist is not found.
    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "organizer" => Ok(Self::Organizer),
            "participant" => Ok(Self::Participant),
            _ => Err(AppError::not_found("unknown area")),
        }
    }
}

pub struct CheckAccessAccountInput {
    pub actor: Option<Actor>,
    pub area: AccessArea,
}

/// Whether a caller may open an area: visitors are `unauthorized`, the other
/// role is `forbidden`. Backs the page guard of the web server.
#[derive(Default)]
pub struct CheckAccessAccountUseCase;

impl CheckAccessAccountUseCase {
    pub fn new() -> Self {
        Self
    }

    pub async fn execute(&self, input: CheckAccessAccountInput) -> Result<(), AppError> {
        let actor = input.actor.ok_or(AccountError::Unauthorized)?;
        match input.area {
            AccessArea::Organizer => actor.require_organizer(),
            AccessArea::Participant => actor.require_participant(),
        }
    }
}

#[cfg(test)]
mod tests {
    use domain::account::{Role, UserId};
    use domain::shared::errors::ErrorKind;

    use super::*;

    #[tokio::test]
    async fn check_access_matrix() {
        use AccessArea::{Organizer, Participant};
        let actor = |role| Some(Actor::create(UserId::generate(), role));
        let cases = [
            (None, Organizer, Some(ErrorKind::Unauthorized)),
            (None, Participant, Some(ErrorKind::Unauthorized)),
            (
                actor(Role::Participant),
                Organizer,
                Some(ErrorKind::Forbidden),
            ),
            (actor(Role::Participant), Participant, None),
            (actor(Role::Organizer), Organizer, None),
            (
                actor(Role::Organizer),
                Participant,
                Some(ErrorKind::Forbidden),
            ),
        ];
        let use_case = CheckAccessAccountUseCase::new();

        for (actor, area, expected) in cases {
            let result = use_case
                .execute(CheckAccessAccountInput { actor, area })
                .await;

            assert_eq!(
                result.err().map(|err| err.kind()),
                expected,
                "{actor:?} {area:?}"
            );
        }
    }

    #[test]
    fn unknown_area_is_not_found() {
        let err = "admin".parse::<AccessArea>().unwrap_err();

        assert_eq!(err.code(), "not_found");
    }
}
