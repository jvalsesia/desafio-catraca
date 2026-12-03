use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use usecase::account::get_current_account::{
    GetCurrentAccountInput, GetCurrentAccountOutput, GetCurrentAccountUseCase,
};

use crate::http::error::HttpError;
use crate::http::middleware::auth::CurrentUser;

/// `GET /api/auth/me` → `200 {"user":{…}}`, or `401` without a session.
pub async fn get_current_account_handler(
    State(get_current_account): State<Arc<GetCurrentAccountUseCase>>,
    CurrentUser(actor): CurrentUser,
) -> Result<Json<GetCurrentAccountOutput>, HttpError> {
    let output = get_current_account
        .execute(GetCurrentAccountInput { actor })
        .await?;
    Ok(Json(output))
}
