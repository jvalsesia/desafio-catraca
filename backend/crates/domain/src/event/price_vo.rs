use super::errors::EventError;

/// R$ 100.000,00.
const MAX_CENTS: i64 = 10_000_000;

/// Price of a ticket in cents, above zero and at most R$ 100.000,00.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Price(i64);

impl Price {
    /// Parses an amount in reais as a person types it: `100`, `100,00`,
    /// `100.00` or `1.234,56`, optionally after `R$`. A leading `-` is read, so
    /// that a negative amount is reported as not positive.
    pub fn create(raw: Option<&str>) -> Result<Self, EventError> {
        let cents = raw
            .and_then(parse_cents)
            .ok_or_else(|| EventError::field("price", "invalid_price"))?;
        if cents <= 0 {
            return Err(EventError::field("price", "price_not_positive"));
        }
        if cents > MAX_CENTS {
            return Err(EventError::field("price", "price_too_high"));
        }
        Ok(Self(cents))
    }

    /// For rehydration from a trusted source (the database).
    pub const fn from_trusted(cents: i64) -> Self {
        Self(cents)
    }

    pub const fn cents(&self) -> i64 {
        self.0
    }
}

/// The signed amount in cents, or `None` when the text is not a price. An
/// amount too large for the type saturates, and is then reported as too high.
fn parse_cents(raw: &str) -> Option<i64> {
    let text = raw.trim();
    let (negative, text) = strip_minus(text);
    let text = text.strip_prefix("R$").map_or(text, str::trim_start);
    let (negative, text) = if negative {
        (true, text)
    } else {
        strip_minus(text)
    };

    let (reais, decimals) = split_amount(text)?;
    let digits = reais
        .bytes()
        .filter(u8::is_ascii_digit)
        .chain(decimals.bytes())
        .chain(std::iter::repeat_n(b'0', 2 - decimals.len()));
    let cents = digits.fold(0_i64, |total, digit| {
        total
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'))
    });
    Some(if negative { -cents } else { cents })
}

fn strip_minus(text: &str) -> (bool, &str) {
    text.strip_prefix('-')
        .map_or((false, text), |rest| (true, rest))
}

/// Splits into the integer part and up to two decimals. The integer part is
/// plain digits with `,` or `.` as decimal mark, or groups of thousands
/// separated by `.` with `,` as decimal mark.
fn split_amount(text: &str) -> Option<(&str, &str)> {
    if let Some((reais, decimals)) = text.split_once(',') {
        let valid = (is_digits(reais) || is_grouped(reais)) && is_decimals(decimals);
        return valid.then_some((reais, decimals));
    }
    if is_digits(text) || is_grouped(text) {
        return Some((text, ""));
    }
    let (reais, decimals) = text.split_once('.')?;
    (is_digits(reais) && is_decimals(decimals)).then_some((reais, decimals))
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_decimals(text: &str) -> bool {
    text.len() <= 2 && is_digits(text)
}

/// `\d{1,3}(\.\d{3})+`.
fn is_grouped(text: &str) -> bool {
    let mut groups = text.split('.');
    let first = groups
        .next()
        .is_some_and(|group| group.len() <= 3 && is_digits(group));
    let rest: Vec<&str> = groups.collect();
    first
        && !rest.is_empty()
        && rest
            .iter()
            .all(|group| group.len() == 3 && is_digits(group))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(raw: Option<&str>) -> &'static str {
        match Price::create(raw) {
            Err(EventError::Validation(fields)) => fields[0].1,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn price_accepts_three_formats() {
        for (raw, cents) in [
            ("100", 10_000),
            ("100,00", 10_000),
            ("100.00", 10_000),
            ("1.234,56", 123_456),
            ("R$ 100,5", 10_050),
            (" R$99,90 ", 9_990),
            ("1.234", 123_400),
            ("0,01", 1),
            ("100.000,00", 10_000_000),
        ] {
            assert_eq!(Price::create(Some(raw)).unwrap().cents(), cents, "{raw}");
        }
    }

    #[test]
    fn price_rejects_bad_values() {
        for raw in [
            "100,555",
            "100.555,1.0",
            "abc",
            "",
            "1,2,3",
            "12.34.56,7",
            "100,",
            ".5",
            "1e3",
            "--1",
            "１００",
        ] {
            assert_eq!(code(Some(raw)), "invalid_price", "{raw}");
        }
        assert_eq!(code(None), "invalid_price");
        for raw in ["0", "0,00", "-10", "-10,00", "-R$ 10", "R$ -10"] {
            assert_eq!(code(Some(raw)), "price_not_positive", "{raw}");
        }
        assert_eq!(code(Some("100000,01")), "price_too_high");
        assert_eq!(code(Some("99999999999999999999")), "price_too_high");
    }
}
