use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use usecase::event::get_owned_event::OwnedEventOutput;
use usecase::event::publish_event::{PublishEventInput, PublishEventUseCase};

use crate::http::error::HttpError;
use crate::http::middleware::auth::CurrentUser;

/// `POST /api/organizer/events/{event_id}/publish` → `200 {"event":{…}}`.
pub async fn publish_event_handler(
    State(publish_event): State<Arc<PublishEventUseCase>>,
    CurrentUser(actor): CurrentUser,
    Path(event_id): Path<String>,
) -> Result<Json<OwnedEventOutput>, HttpError> {
    let output = publish_event
        .execute(PublishEventInput { actor, event_id })
        .await?;
    Ok(Json(output))
}
