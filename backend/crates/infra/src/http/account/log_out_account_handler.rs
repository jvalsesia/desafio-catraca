use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use usecase::account::log_out_account::{LogOutAccountInput, LogOutAccountUseCase};

use crate::http::error::HttpError;
use crate::http::middleware::session_cookie;

/// `POST /api/auth/logout` → `204`, with or without a session. The session is
/// deleted on the server and the cookie cleared in the browser.
pub async fn log_out_account_handler(
    State(log_out_account): State<Arc<LogOutAccountUseCase>>,
    headers: HeaderMap,
) -> Result<(StatusCode, [(HeaderName, HeaderValue); 1]), HttpError> {
    log_out_account
        .execute(LogOutAccountInput {
            session_token: session_cookie::session_token(&headers),
        })
        .await?;

    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, session_cookie::cleared())],
    ))
}
