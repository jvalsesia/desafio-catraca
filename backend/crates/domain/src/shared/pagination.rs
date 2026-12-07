use serde::Serialize;

const DEFAULT_PAGE_SIZE: i64 = 50;
const MAX_PAGE_SIZE: i64 = 100;

/// Accepted by List/Search use cases — and only by them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageInput {
    page: u32,
    page_size: u32,
}

impl PageInput {
    /// `page` is 1-based. Absent values take the defaults (page 1, 50 items);
    /// out-of-range values are clamped, not rejected.
    pub fn new(page: Option<i64>, page_size: Option<i64>) -> Self {
        let page = page.unwrap_or(1).clamp(1, i64::from(u32::MAX));
        let page_size = page_size
            .unwrap_or(DEFAULT_PAGE_SIZE)
            .clamp(1, MAX_PAGE_SIZE);
        Self {
            page: page as u32,
            page_size: page_size as u32,
        }
    }

    pub const fn page(&self) -> u32 {
        self.page
    }

    pub const fn page_size(&self) -> u32 {
        self.page_size
    }

    /// How many items come before this page.
    pub fn offset(&self) -> u64 {
        u64::from(self.page - 1) * u64::from(self.page_size)
    }
}

/// One page of a list, with the size of the whole list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageOutput<T> {
    pub items: Vec<T>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_input_clamps() {
        let low = PageInput::new(Some(0), Some(0));
        assert_eq!((low.page(), low.page_size(), low.offset()), (1, 1, 0));

        let high = PageInput::new(Some(3), Some(500));
        assert_eq!(
            (high.page(), high.page_size(), high.offset()),
            (3, 100, 200)
        );

        let negative = PageInput::new(Some(-4), Some(-1));
        assert_eq!((negative.page(), negative.page_size()), (1, 1));
    }

    #[test]
    fn page_input_has_defaults() {
        let page = PageInput::new(None, None);

        assert_eq!((page.page(), page.page_size()), (1, 50));
    }
}
