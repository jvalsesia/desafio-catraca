use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use usecase::storefront::browse_storefront_events::{
    BrowseStorefrontEventsUseCase, StorefrontEventsOutput,
};

use crate::http::error::HttpError;

/// `GET /api/storefront/events` → `200 {"items":[…]}`. Public: no extractor, so
/// a stale cookie never breaks the page.
pub async fn list_storefront_events_handler(
    State(browse_storefront_events): State<Arc<BrowseStorefrontEventsUseCase>>,
) -> Result<Json<StorefrontEventsOutput>, HttpError> {
    let output = browse_storefront_events.execute().await?;
    Ok(Json(output))
}
