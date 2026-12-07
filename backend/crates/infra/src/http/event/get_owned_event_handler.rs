use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use usecase::event::get_owned_event::{GetOwnedEventInput, GetOwnedEventUseCase, OwnedEventOutput};

use crate::http::error::HttpError;
use crate::http::middleware::auth::CurrentUser;

/// `GET /api/organizer/events/{event_id}` → `200 {"event":{…}}`. The web server
/// asks it too, before serving the event's management page.
pub async fn get_owned_event_handler(
    State(get_owned_event): State<Arc<GetOwnedEventUseCase>>,
    CurrentUser(actor): CurrentUser,
    Path(event_id): Path<String>,
) -> Result<Json<OwnedEventOutput>, HttpError> {
    let output = get_owned_event
        .execute(GetOwnedEventInput { actor, event_id })
        .await?;
    Ok(Json(output))
}
