use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use usecase::account::check_access_account::{
    AccessArea, CheckAccessAccountInput, CheckAccessAccountUseCase,
};

use crate::http::error::HttpError;
use crate::http::middleware::auth::MaybeUser;

/// `GET /api/auth/access/{area}` → `204` when the caller may open the area,
/// `401` without a session, `403` for the other role, `404` for an area that
/// does not exist.
pub async fn check_access_account_handler(
    State(check_access_account): State<Arc<CheckAccessAccountUseCase>>,
    Path(area): Path<String>,
    MaybeUser(actor): MaybeUser,
) -> Result<StatusCode, HttpError> {
    let area: AccessArea = area.parse()?;
    check_access_account
        .execute(CheckAccessAccountInput { actor, area })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
