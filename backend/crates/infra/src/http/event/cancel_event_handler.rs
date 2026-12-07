use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use usecase::event::cancel_event::{CancelEventInput, CancelEventUseCase};
use usecase::event::get_owned_event::OwnedEventOutput;

use crate::http::error::HttpError;
use crate::http::middleware::auth::CurrentUser;

/// `POST /api/organizer/events/{event_id}/cancel` → `200 {"event":{…}}`.
pub async fn cancel_event_handler(
    State(cancel_event): State<Arc<CancelEventUseCase>>,
    CurrentUser(actor): CurrentUser,
    Path(event_id): Path<String>,
) -> Result<Json<OwnedEventOutput>, HttpError> {
    let output = cancel_event
        .execute(CancelEventInput { actor, event_id })
        .await?;
    Ok(Json(output))
}
