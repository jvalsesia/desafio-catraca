use chrono::{DateTime, Utc};

use super::email_vo::Email;
use super::password_hash_vo::PasswordHash;
use super::role_vo::Role;
use super::user_name_vo::UserName;
use crate::shared::id::Id;

pub type UserId = Id<User>;

/// An account. Its fields are valid by construction.
#[derive(Debug, Clone)]
pub struct User {
    id: UserId,
    name: UserName,
    email: Email,
    role: Role,
    password_hash: PasswordHash,
    created_at: DateTime<Utc>,
}

impl User {
    /// A new account from sign-up. It never takes a role: every account created
    /// by the product is a participant (organizers come from the seed).
    pub fn create(
        name: UserName,
        email: Email,
        password_hash: PasswordHash,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: UserId::generate(),
            name,
            email,
            role: Role::Participant,
            password_hash,
            created_at: now,
        }
    }

    /// Rehydrates a stored account, without applying creation rules.
    pub fn restore(
        id: UserId,
        name: UserName,
        email: Email,
        role: Role,
        password_hash: PasswordHash,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            name,
            email,
            role,
            password_hash,
            created_at,
        }
    }

    pub const fn id(&self) -> UserId {
        self.id
    }

    pub const fn name(&self) -> &UserName {
        &self.name
    }

    pub const fn email(&self) -> &Email {
        &self.email
    }

    pub const fn role(&self) -> Role {
        self.role
    }

    pub const fn password_hash(&self) -> &PasswordHash {
        &self.password_hash
    }

    pub const fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_account_is_a_participant() {
        let user = User::create(
            UserName::create("Ana Souza").unwrap(),
            Email::create("ana@x.com").unwrap(),
            PasswordHash::create("hash".to_owned()).unwrap(),
            Utc::now(),
        );

        assert_eq!(user.role(), Role::Participant);
        assert_eq!(user.name().as_str(), "Ana Souza");
        assert_eq!(user.email().as_str(), "ana@x.com");
    }
}
