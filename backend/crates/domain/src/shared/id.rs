use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use uuid::Uuid;

use super::errors::AppError;

/// Identifier typed by the aggregate it belongs to: `Id<User>` and `Id<Video>`
/// are different types, so the compiler rejects a mix-up.
///
/// Generated in the domain, never by the database.
pub struct Id<T> {
    value: Uuid,
    // `fn() -> T` keeps `Id<T>` Copy + Send + Sync whatever `T` is.
    marker: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    pub fn generate() -> Self {
        Self::from_uuid(Uuid::new_v4())
    }

    /// For rehydration from a trusted source (the database).
    pub const fn from_uuid(value: Uuid) -> Self {
        Self {
            value,
            marker: PhantomData,
        }
    }

    /// For untrusted input (path parameters, request bodies).
    pub fn parse(raw: &str) -> Result<Self, AppError> {
        Uuid::parse_str(raw)
            .map(Self::from_uuid)
            .map_err(|_| AppError::invalid_id(raw))
    }

    pub const fn as_uuid(&self) -> Uuid {
        self.value
    }
}

// Implemented by hand: `#[derive]` would demand the same trait of `T`.

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T> Eq for Id<T> {}

impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({})", self.value)
    }
}

impl<T> fmt::Display for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.value.fmt(f)
    }
}

/// The prefix of an aggregate's public id, e.g. `evt_` for events.
pub trait IdPrefix {
    const PREFIX: &'static str;
}

/// How many characters of `[a-z0-9]` follow the prefix.
const SUFFIX_LEN: usize = 10;
const SUFFIX_ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

/// Public identifier shown to people and partners: `<prefix>` followed by ten
/// lowercase letters or digits, typed by its aggregate like [`Id`].
///
/// Generated in the domain, never by the database.
pub struct PrefixedId<T> {
    value: String,
    marker: PhantomData<fn() -> T>,
}

impl<T: IdPrefix> PrefixedId<T> {
    pub fn generate() -> Self {
        // The random bits of a v4 UUID, written in base 36.
        let mut random = Uuid::new_v4().as_u128();
        let mut value = String::from(T::PREFIX);
        let base = SUFFIX_ALPHABET.len() as u128;
        for _ in 0..SUFFIX_LEN {
            value.push(char::from(SUFFIX_ALPHABET[(random % base) as usize]));
            random /= base;
        }
        Self::from_trusted(value)
    }

    /// For untrusted input (path parameters, request bodies).
    pub fn parse(raw: &str) -> Result<Self, AppError> {
        let well_formed = raw.strip_prefix(T::PREFIX).is_some_and(|suffix| {
            suffix.len() == SUFFIX_LEN && suffix.bytes().all(|b| SUFFIX_ALPHABET.contains(&b))
        });
        if well_formed {
            Ok(Self::from_trusted(raw.to_owned()))
        } else {
            Err(AppError::invalid_id(raw))
        }
    }
}

impl<T> PrefixedId<T> {
    /// For rehydration from a trusted source (the database).
    pub const fn from_trusted(value: String) -> Self {
        Self {
            value,
            marker: PhantomData,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }
}

impl<T> Clone for PrefixedId<T> {
    fn clone(&self) -> Self {
        Self::from_trusted(self.value.clone())
    }
}

impl<T> PartialEq for PrefixedId<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T> Eq for PrefixedId<T> {}

impl<T> Hash for PrefixedId<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<T> fmt::Debug for PrefixedId<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PrefixedId({})", self.value)
    }
}

impl<T> fmt::Display for PrefixedId<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.value.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Thing;

    #[test]
    fn parse_round_trips_through_display() {
        let id = Id::<Thing>::generate();
        assert_eq!(Id::<Thing>::parse(&id.to_string()).unwrap(), id);
    }

    #[test]
    fn parse_rejects_garbage() {
        let err = Id::<Thing>::parse("not-a-uuid").unwrap_err();
        assert_eq!(err.code(), "invalid_id");
    }

    struct Event;

    impl IdPrefix for Event {
        const PREFIX: &'static str = "evt_";
    }

    #[test]
    fn prefixed_id_has_prefix_and_ten_lowercase_alphanumerics() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..1_000 {
            let id = PrefixedId::<Event>::generate();
            let suffix = id.as_str().strip_prefix("evt_").unwrap();
            assert_eq!(suffix.len(), 10, "{id}");
            assert!(
                suffix
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                "{id}"
            );
            assert_eq!(PrefixedId::<Event>::parse(id.as_str()).unwrap(), id);
            assert!(seen.insert(id));
        }
    }

    #[test]
    fn prefixed_id_parse_rejects_other_shapes() {
        for raw in [
            "evt_ABCDEFGHIJ",
            "evt_short",
            "evt_abcdefghijk",
            "evt_abcde-ghij",
            "tkt_abcdefghij",
            "67e55044-10b1-426f-9247-bb680e5fe0c8",
            "",
        ] {
            let err = PrefixedId::<Event>::parse(raw).unwrap_err();
            assert_eq!(err.code(), "invalid_id", "{raw}");
        }
    }
}
