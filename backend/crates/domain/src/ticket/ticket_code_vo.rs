use uuid::Uuid;

use super::errors::TicketError;

/// The 31 characters of a code: no `I`, `L`, `O`, `0` or `1`, which are easy to
/// confuse when read aloud or typed.
pub const ALPHABET: &[u8; 31] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const LENGTH: usize = 8;

/// What the participant shows at the door: 8 characters of [`ALPHABET`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TicketCode(String);

impl TicketCode {
    /// A random code: the random bits of a v4 UUID written in base 31.
    pub fn generate() -> Self {
        let mut random = Uuid::new_v4().as_u128();
        let base = ALPHABET.len() as u128;
        let mut value = String::with_capacity(LENGTH);
        for _ in 0..LENGTH {
            value.push(char::from(ALPHABET[(random % base) as usize]));
            random /= base;
        }
        Self(value)
    }

    /// Strict: exactly 8 characters of the alphabet, upper case. A caller that
    /// reads codes typed by people trims and uppercases first.
    pub fn create(raw: &str) -> Result<Self, TicketError> {
        if raw.len() == LENGTH && raw.bytes().all(|b| ALPHABET.contains(&b)) {
            Ok(Self(raw.to_owned()))
        } else {
            Err(TicketError::InvalidRequest)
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

    #[test]
    fn ticket_code_generate_uses_the_alphabet() {
        for _ in 0..10_000 {
            let code = TicketCode::generate();
            let text = code.as_str();
            assert_eq!(text.len(), 8, "{text}");
            assert!(
                text.bytes().all(|b| ALPHABET.contains(&b)),
                "{text} has a character outside the alphabet"
            );
            assert!(
                !text.contains(['I', 'L', 'O', '0', '1']),
                "{text} has a confusable character"
            );
            assert_eq!(TicketCode::create(text).unwrap(), code);
        }
    }

    #[test]
    fn ticket_code_create_is_strict() {
        for raw in [
            "abcdefgh",
            "ABCDEFG",
            "ABCDEFGI",
            "ABCDEFGHJ",
            "",
            "ABCDEFG0",
        ] {
            assert_eq!(
                TicketCode::create(raw),
                Err(TicketError::InvalidRequest),
                "{raw}"
            );
        }
        assert_eq!(TicketCode::create("K7Q2M9XA").unwrap().as_str(), "K7Q2M9XA");
    }
}
