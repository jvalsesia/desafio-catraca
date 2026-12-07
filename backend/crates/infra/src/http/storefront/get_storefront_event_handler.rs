use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use usecase::storefront::get_storefront_event::{
    GetStorefrontEventInput, GetStorefrontEventUseCase, StorefrontEventDetailOutput,
};

use crate::http::error::HttpError;

/// `GET /api/storefront/events/{event_id}` → `200 {"event":{…}}`. Public. The
/// web server asks it too, before serving the event's page.
pub async fn get_storefront_event_handler(
    State(get_storefront_event): State<Arc<GetStorefrontEventUseCase>>,
    Path(event_id): Path<String>,
) -> Result<Json<StorefrontEventDetailOutput>, HttpError> {
    let output = get_storefront_event
        .execute(GetStorefrontEventInput { event_id })
        .await?;
    Ok(Json(output))
}
