use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use usecase::event::edit_event::{EditEventInput, EditEventUseCase};
use usecase::event::get_owned_event::OwnedEventOutput;

use super::create_event_handler::EventBody;
use crate::http::error::HttpError;
use crate::http::extract::ApiJson;
use crate::http::middleware::auth::CurrentUser;

/// `PUT /api/organizer/events/{event_id}` → `200 {"event":{…}}`.
pub async fn edit_event_handler(
    State(edit_event): State<Arc<EditEventUseCase>>,
    CurrentUser(actor): CurrentUser,
    Path(event_id): Path<String>,
    ApiJson(body): ApiJson<EventBody>,
) -> Result<Json<OwnedEventOutput>, HttpError> {
    let output = edit_event
        .execute(EditEventInput {
            actor,
            event_id,
            details: body.into(),
        })
        .await?;
    Ok(Json(output))
}
