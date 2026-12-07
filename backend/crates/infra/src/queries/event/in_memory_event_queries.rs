use std::sync::Arc;

use async_trait::async_trait;
use domain::account::UserId;
use domain::event::{Event, EventId, EventQueries, EventRepository, EventSummary, EventView};
use domain::shared::errors::AppError;
use domain::shared::pagination::{PageInput, PageOutput};

use crate::repository::event::in_memory_event_repository::InMemoryEventRepository;

/// Test fake: reads what the repository fake holds.
pub struct InMemoryEventQueries {
    events: Arc<InMemoryEventRepository>,
}

impl InMemoryEventQueries {
    pub fn new(events: Arc<InMemoryEventRepository>) -> Self {
        Self { events }
    }
}

#[async_trait]
impl EventQueries for InMemoryEventQueries {
    async fn list_owned(
        &self,
        owner_id: UserId,
        page: &PageInput,
    ) -> Result<PageOutput<EventSummary>, AppError> {
        let mut owned: Vec<Event> = self
            .events
            .all()
            .into_iter()
            .filter(|event| event.is_owned_by(owner_id))
            .collect();
        owned.sort_by(|a, b| {
            (a.starts_at().instant(), a.created_at(), a.id().as_str()).cmp(&(
                b.starts_at().instant(),
                b.created_at(),
                b.id().as_str(),
            ))
        });
        let total = owned.len() as u64;
        let items = owned
            .iter()
            .skip(usize::try_from(page.offset()).unwrap_or(usize::MAX))
            .take(page.page_size() as usize)
            .map(|event| EventSummary {
                id: event.id().clone(),
                name: event.name().as_str().to_owned(),
                starts_at: event.starts_at().instant(),
                venue: event.venue().as_str().to_owned(),
                status: event.status(),
            })
            .collect();
        Ok(PageOutput {
            items,
            page: page.page(),
            page_size: page.page_size(),
            total,
        })
    }

    async fn find_by_id(&self, id: &EventId) -> Result<Option<EventView>, AppError> {
        Ok(self.events.find_by_id(id).await?.map(|event| EventView {
            id: event.id().clone(),
            owner_id: event.owner_id(),
            name: event.name().as_str().to_owned(),
            starts_at: event.starts_at().instant(),
            venue: event.venue().as_str().to_owned(),
            capacity: event.capacity().value(),
            price_cents: event.price().cents(),
            status: event.status(),
            created_at: event.created_at(),
            cancelled_at: event.cancelled_at(),
        }))
    }
}
