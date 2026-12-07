use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use domain::event::RawEventDetails;
use serde::Deserialize;
use usecase::event::create_event::{CreateEventInput, CreateEventUseCase};
use usecase::event::get_owned_event::OwnedEventOutput;

use crate::http::error::HttpError;
use crate::http::extract::ApiJson;
use crate::http::middleware::auth::CurrentUser;

/// The body of create and edit. Every member is optional here, so that a
/// missing one is reported with its field's code; a member of the wrong JSON
/// type is `invalid_request`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventBody {
    name: Option<String>,
    starts_at: Option<String>,
    venue: Option<String>,
    capacity: Option<f64>,
    price: Option<String>,
}

impl From<EventBody> for RawEventDetails {
    fn from(body: EventBody) -> Self {
        Self::new(
            body.name,
            body.starts_at,
            body.venue,
            body.capacity,
            body.price,
        )
    }
}

/// `POST /api/organizer/events` → `201 {"event":{…}}`, a draft.
pub async fn create_event_handler(
    State(create_event): State<Arc<CreateEventUseCase>>,
    CurrentUser(actor): CurrentUser,
    ApiJson(body): ApiJson<EventBody>,
) -> Result<(StatusCode, Json<OwnedEventOutput>), HttpError> {
    let output = create_event
        .execute(CreateEventInput {
            actor,
            details: body.into(),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(output)))
}
