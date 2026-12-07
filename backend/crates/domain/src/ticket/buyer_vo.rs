use super::errors::TicketError;
use super::sales_channel_vo::SalesChannel;
use crate::account::{Email, UserId};

/// Who bought the ticket: a participant of the storefront, or the e-mail a
/// partner gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Buyer {
    Participant(UserId),
    Partner(Email),
}

impl Buyer {
    /// Rebuilds a stored buyer: the channel decides which of the two is set.
    pub fn create(
        channel: SalesChannel,
        user_id: Option<UserId>,
        email: Option<Email>,
    ) -> Result<Self, TicketError> {
        match (channel, user_id, email) {
            (SalesChannel::Storefront, Some(user_id), None) => Ok(Self::Participant(user_id)),
            (SalesChannel::Partner, None, Some(email)) => Ok(Self::Partner(email)),
            _ => Err(TicketError::InvalidStoredValue("buyer")),
        }
    }

    pub const fn channel(&self) -> SalesChannel {
        match self {
            Self::Participant(_) => SalesChannel::Storefront,
            Self::Partner(_) => SalesChannel::Partner,
        }
    }

    pub const fn user_id(&self) -> Option<UserId> {
        match self {
            Self::Participant(user_id) => Some(*user_id),
            Self::Partner(_) => None,
        }
    }

    pub const fn email(&self) -> Option<&Email> {
        match self {
            Self::Participant(_) => None,
            Self::Partner(email) => Some(email),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buyer_create_requires_the_member_of_its_channel() {
        let user = UserId::generate();
        let email = Email::create("ana@example.com").unwrap();

        let participant = Buyer::create(SalesChannel::Storefront, Some(user), None).unwrap();
        assert_eq!(participant.channel(), SalesChannel::Storefront);
        assert_eq!(participant.user_id(), Some(user));
        assert_eq!(participant.email(), None);

        let partner = Buyer::create(SalesChannel::Partner, None, Some(email.clone())).unwrap();
        assert_eq!(partner.channel(), SalesChannel::Partner);
        assert_eq!(partner.user_id(), None);
        assert_eq!(partner.email(), Some(&email));
    }

    #[test]
    fn buyer_create_rejects_an_incoherent_row() {
        let user = UserId::generate();
        let email = Email::create("ana@example.com").unwrap();
        let cases = [
            (SalesChannel::Storefront, None, None),
            (SalesChannel::Storefront, None, Some(email.clone())),
            (SalesChannel::Storefront, Some(user), Some(email.clone())),
            (SalesChannel::Partner, None, None),
            (SalesChannel::Partner, Some(user), None),
            (SalesChannel::Partner, Some(user), Some(email)),
        ];
        for (channel, user_id, email) in cases {
            assert_eq!(
                Buyer::create(channel, user_id, email),
                Err(TicketError::InvalidStoredValue("buyer"))
            );
        }
    }
}
