use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use serde::Deserialize;
use usecase::account::sign_up_account::{
    SignUpAccountInput, SignUpAccountOutput, SignUpAccountUseCase,
};

use crate::http::error::HttpError;
use crate::http::extract::ApiJson;
use crate::http::middleware::session_cookie;

/// Unknown members, such as `role`, are ignored.
#[derive(Deserialize)]
pub struct SignUpAccountBody {
    name: String,
    email: String,
    password: String,
}

/// `POST /api/auth/signup` → `201 {"user":{…}}` with the session cookie.
pub async fn sign_up_account_handler(
    State(sign_up_account): State<Arc<SignUpAccountUseCase>>,
    ApiJson(body): ApiJson<SignUpAccountBody>,
) -> Result<
    (
        StatusCode,
        [(HeaderName, HeaderValue); 1],
        Json<SignUpAccountOutput>,
    ),
    HttpError,
> {
    let output = sign_up_account
        .execute(SignUpAccountInput {
            name: body.name,
            email: body.email,
            password: body.password,
        })
        .await?;
    let cookie = session_cookie::issued(output.session_token.expose(), output.session_ttl)?;

    Ok((
        StatusCode::CREATED,
        [(header::SET_COOKIE, cookie)],
        Json(output),
    ))
}
