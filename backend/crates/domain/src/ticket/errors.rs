use crate::shared::errors::{AppError, ErrorKind};

/// Code of the `AppError` that a ticket save raises when the code is already
/// taken. The purchase use case recognizes it and issues a new code.
const CODE_TAKEN: &str = "ticket_code_taken";

/// Everything that can go wrong with a ticket.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TicketError {
    /// A card number or a partner e-mail with the wrong shape. Carries no
    /// field detail.
    #[error("the purchase request is invalid")]
    InvalidRequest,
    /// Unknown, malformed, draft or cancelled event.
    #[error("the event is not available")]
    EventNotAvailable,
    #[error("no seat is available")]
    SoldOut,
    /// The new capacity is below the seats that tickets occupy.
    #[error("the capacity is below the {occupied} occupied seats")]
    CapacityBelowOccupied { occupied: i64 },
    #[error("only a confirmed ticket can be checked in")]
    NotConfirmed,
    #[error("the ticket is already checked in")]
    AlreadyCheckedIn,
    /// The generated code belongs to another ticket.
    #[error("the ticket code is already taken")]
    CodeTaken,
    /// A stored value no longer fits the model: a bug or a hand-edited row.
    #[error("invalid stored value: {0}")]
    InvalidStoredValue(&'static str),
}

impl TicketError {
    /// Whether `err` is the failure of a save whose code is already taken.
    pub fn is_code_taken(err: &AppError) -> bool {
        err.code() == CODE_TAKEN
    }
}

impl From<TicketError> for AppError {
    fn from(err: TicketError) -> Self {
        let message = err.to_string();
        match err {
            TicketError::InvalidRequest => {
                Self::new(ErrorKind::Invalid, "invalid_request", message)
            }
            TicketError::EventNotAvailable => {
                Self::new(ErrorKind::NotFound, "event_not_available", message)
            }
            TicketError::SoldOut => Self::new(ErrorKind::Conflict, "sold_out", message),
            TicketError::CapacityBelowOccupied { occupied } => {
                Self::validation(vec![("capacity", "capacity_below_occupied")])
                    .with_param("occupiedSeats", occupied)
            }
            TicketError::NotConfirmed => {
                Self::new(ErrorKind::Conflict, "ticket_not_confirmed", message)
            }
            TicketError::AlreadyCheckedIn => {
                Self::new(ErrorKind::Conflict, "ticket_already_checked_in", message)
            }
            TicketError::CodeTaken => Self::new(ErrorKind::Internal, CODE_TAKEN, message),
            TicketError::InvalidStoredValue(_) => Self::internal(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_variant_maps_to_its_kind_and_code() {
        let cases = [
            (
                TicketError::InvalidRequest,
                ErrorKind::Invalid,
                "invalid_request",
            ),
            (
                TicketError::EventNotAvailable,
                ErrorKind::NotFound,
                "event_not_available",
            ),
            (TicketError::SoldOut, ErrorKind::Conflict, "sold_out"),
            (
                TicketError::CapacityBelowOccupied { occupied: 3 },
                ErrorKind::Invalid,
                "validation_failed",
            ),
            (
                TicketError::NotConfirmed,
                ErrorKind::Conflict,
                "ticket_not_confirmed",
            ),
            (
                TicketError::AlreadyCheckedIn,
                ErrorKind::Conflict,
                "ticket_already_checked_in",
            ),
            (
                TicketError::CodeTaken,
                ErrorKind::Internal,
                "ticket_code_taken",
            ),
            (
                TicketError::InvalidStoredValue("status"),
                ErrorKind::Internal,
                "internal_error",
            ),
        ];
        for (error, kind, code) in cases {
            let app = AppError::from(error);
            assert_eq!(app.kind(), kind, "{code}");
            assert_eq!(app.code(), code);
        }
    }

    #[test]
    fn capacity_below_occupied_carries_the_field_and_the_number() {
        let app = AppError::from(TicketError::CapacityBelowOccupied { occupied: 3 });

        assert_eq!(app.fields(), [("capacity", "capacity_below_occupied")]);
        assert_eq!(app.params(), [("occupiedSeats", 3)]);
    }

    #[test]
    fn only_the_code_taken_error_is_recognized_as_taken() {
        assert!(TicketError::is_code_taken(&TicketError::CodeTaken.into()));
        assert!(!TicketError::is_code_taken(&TicketError::SoldOut.into()));
        assert!(!TicketError::is_code_taken(&AppError::internal("boom")));
    }
}
