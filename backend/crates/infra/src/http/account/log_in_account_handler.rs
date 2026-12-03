use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderName, HeaderValue, header};
use serde::Deserialize;
use usecase::account::log_in_account::{
    LogInAccountInput, LogInAccountOutput, LogInAccountUseCase,
};

use crate::http::error::HttpError;
use crate::http::extract::ApiJson;
use crate::http::middleware::session_cookie;

#[derive(Deserialize)]
pub struct LogInAccountBody {
    email: String,
    password: String,
}

/// `POST /api/auth/login` → `200 {"user":{…}}` with the session cookie.
pub async fn log_in_account_handler(
    State(log_in_account): State<Arc<LogInAccountUseCase>>,
    ApiJson(body): ApiJson<LogInAccountBody>,
) -> Result<([(HeaderName, HeaderValue); 1], Json<LogInAccountOutput>), HttpError> {
    let output = log_in_account
        .execute(LogInAccountInput {
            email: body.email,
            password: body.password,
        })
        .await?;
    let cookie = session_cookie::issued(output.session_token.expose(), output.session_ttl)?;

    Ok(([(header::SET_COOKIE, cookie)], Json(output)))
}
