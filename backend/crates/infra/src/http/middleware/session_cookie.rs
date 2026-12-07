//! The `catraca_session` cookie: how it is read, sent and cleared.
//!
//! `HttpOnly` keeps it away from scripts and `SameSite=Lax` from cross-site
//! form posts. There is no `Secure`: the product runs on plain
//! `http://localhost`.

use std::time::Duration;

use axum::http::{HeaderMap, HeaderValue, header};
use domain::shared::errors::AppError;

pub const SESSION_COOKIE: &str = "catraca_session";

const ATTRIBUTES: &str = "HttpOnly; SameSite=Lax; Path=/";

const CLEARED: &str = "catraca_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0";

/// The session token the request carries, if any.
pub fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, value)| *name == SESSION_COOKIE && !value.is_empty())
        .map(|(_, value)| value.to_owned())
}

/// `Set-Cookie` value that stores the token for as long as the session lasts
/// without use.
pub fn issued(token: &str, ttl: Duration) -> Result<HeaderValue, AppError> {
    let cookie = format!(
        "{SESSION_COOKIE}={token}; {ATTRIBUTES}; Max-Age={}",
        ttl.as_secs()
    );
    HeaderValue::try_from(cookie).map_err(AppError::internal)
}

/// `Set-Cookie` value that makes the browser drop the cookie.
pub fn cleared() -> HeaderValue {
    HeaderValue::from_static(CLEARED)
}

/// Whether a response already decides what happens to the cookie.
pub fn is_decided_by(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| value.split_once('='))
        .any(|(name, _)| name == SESSION_COOKIE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(cookies: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for cookie in cookies {
            headers.append(header::COOKIE, HeaderValue::from_str(cookie).unwrap());
        }
        headers
    }

    #[test]
    fn reads_the_token_among_other_cookies() {
        for cookies in [
            &["catraca_session=abc"][..],
            &["theme=dark; catraca_session=abc; other=1"],
            &["theme=dark", "catraca_session=abc"],
        ] {
            assert_eq!(session_token(&headers(cookies)).as_deref(), Some("abc"));
        }
    }

    #[test]
    fn missing_empty_or_lookalike_cookies_give_no_token() {
        for cookies in [
            &[][..],
            &["catraca_session="],
            &["xcatraca_session=abc"],
            &["catraca_session"],
        ] {
            assert_eq!(session_token(&headers(cookies)), None, "{cookies:?}");
        }
    }

    #[test]
    fn issued_cookie_has_the_session_attributes() {
        let value = issued("abc", Duration::from_secs(604_800)).unwrap();

        assert_eq!(
            value.to_str().unwrap(),
            "catraca_session=abc; HttpOnly; SameSite=Lax; Path=/; Max-Age=604800"
        );
    }

    #[test]
    fn cleared_cookie_expires_at_once() {
        assert_eq!(
            cleared().to_str().unwrap(),
            "catraca_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0"
        );
    }
}
