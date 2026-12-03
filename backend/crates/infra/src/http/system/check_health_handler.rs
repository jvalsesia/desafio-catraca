use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use usecase::system::check_health::{CheckHealthOutput, CheckHealthUseCase};

use crate::http::error::HttpError;

/// `GET /health` → `200 {"status":"ok"}`, or `503 {"error":"unavailable"}`
/// when the database does not answer.
pub async fn check_health_handler(
    State(check_health): State<Arc<CheckHealthUseCase>>,
) -> Result<Json<CheckHealthOutput>, HttpError> {
    let output = check_health.execute(()).await?;
    Ok(Json(output))
}
