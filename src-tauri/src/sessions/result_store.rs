//! Buffered editor results, kept in Rust memory so pages are served without touching the database. They
//! share one memory budget; releasing a result gives its share back.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures_util::future::BoxFuture;
use serde::Serialize;

use crate::domain::{ColumnMeta, Row, SortKey};

use super::memory_budget::{BufferCharge, MemoryBudget};
use super::pool::SessionResource;
use super::row_window::clamp_page_size;

/// One page of a stored result.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedPage {
    pub rows: Vec<Row>,
    pub offset: u64,
    pub page_size: u64,
    pub has_more: bool,
}

struct StoredResult {
    session_id: String,
    columns: Arc<[ColumnMeta]>,
    /// Shared, so an export reads every row without copying them or holding the store's lock. A fetch that
    /// adds rows copies them only while an export still reads the old ones.
    rows: Arc<Vec<Row>>,
    /// What the rows take from the budget, given back when the result is freed.
    _charge: Arc<BufferCharge>,
    /// The user's sort, most significant key first; empty for the order the database returned.
    sort: Vec<SortKey>,
    /// Positions in `rows`, in the order pages show them; `None` while unsorted. Shared like `rows`, so a
    /// sort reorders positions and never the rows themselves.
    order: Option<Arc<Vec<usize>>>,
    /// Bumped by every sort request, so a sort that finishes after a newer one was asked for is dropped.
    sort_generation: u64,
}

/// Every row of a stored result, shared with the store.
#[derive(Debug, Clone)]
pub struct ResultSnapshot {
    pub session_id: String,
    pub columns: Arc<[ColumnMeta]>,
    pub rows: Arc<Vec<Row>>,
    /// The order the grid shows the rows in (see `StoredResult::order`); `None` is the database's order.
    pub order: Option<Arc<Vec<usize>>>,
}

impl ResultSnapshot {
    /// Every row, in the order the grid shows them: what visible row positions (a page, a selection) index.
    pub fn visible_rows(&self) -> Vec<&Row> {
        match &self.order {
            Some(order) => order
                .iter()
                .filter_map(|&position| self.rows.get(position))
                .collect(),
            None => self.rows.iter().collect(),
        }
    }
}

/// What a sort reads, taken from the store so the sort runs without holding its lock.
#[derive(Debug, Clone)]
pub struct SortSource {
    pub columns: Arc<[ColumnMeta]>,
    pub rows: Arc<Vec<Row>>,
    /// Hand it back to [`ResultStore::finish_sort`]; a newer sort makes it stale.
    pub generation: u64,
}

/// Results by generated id, each owned by a session.
#[derive(Default)]
pub struct ResultStore {
    results: Mutex<HashMap<String, StoredResult>>,
    next_id: AtomicU64,
    budget: Arc<MemoryBudget>,
}

impl ResultStore {
    /// A store whose results may hold `bytes` of rows together.
    pub fn with_memory_budget(bytes: u64) -> Self {
        Self {
            budget: Arc::new(MemoryBudget::new(bytes)),
            ..Self::default()
        }
    }

    /// A new, empty charge against the store's budget, for a run to buffer its rows under.
    pub fn new_charge(&self) -> Arc<BufferCharge> {
        BufferCharge::new(Arc::clone(&self.budget))
    }

    /// Stores the result for `session_id`, with what its rows were charged, and returns the new result id.
    pub fn insert(
        &self,
        session_id: &str,
        columns: Vec<ColumnMeta>,
        rows: Vec<Row>,
        charge: Arc<BufferCharge>,
    ) -> String {
        let result_id = format!(
            "result-{}",
            self.next_id.fetch_add(1, Ordering::Relaxed) + 1
        );
        self.lock().insert(
            result_id.clone(),
            StoredResult {
                session_id: session_id.to_owned(),
                columns: columns.into(),
                rows: Arc::new(rows),
                _charge: charge,
                sort: Vec::new(),
                order: None,
                sort_generation: 0,
            },
        );
        result_id
    }

    /// Up to `page_size` rows (default 100, maximum 500) from `offset`, counted in the order the result is
    /// sorted in; `None` when the result is unknown. An offset past the end is an empty page.
    pub fn page(
        &self,
        result_id: &str,
        offset: u64,
        page_size: Option<u64>,
    ) -> Option<FetchedPage> {
        let results = self.lock();
        let stored = results.get(result_id)?;
        let total = stored.rows.len();
        let start = usize::try_from(offset).map_or(total, |start| start.min(total));
        let page_size = clamp_page_size(page_size);
        let page = usize::try_from(page_size).unwrap_or(usize::MAX);
        let end = start.saturating_add(page).min(total);
        Some(FetchedPage {
            rows: match &stored.order {
                Some(order) => order[start..end]
                    .iter()
                    .filter_map(|&position| stored.rows.get(position).cloned())
                    .collect(),
                None => stored.rows[start..end].to_vec(),
            },
            offset,
            page_size,
            has_more: end < total,
        })
    }

    /// Adds rows a fetch read to the end of a result and returns how many it holds now; `None` when the result
    /// is unknown (it was released meanwhile). A sorted result shows the new rows after the sorted ones, in the
    /// order they arrived, until it is sorted again.
    pub fn append(&self, result_id: &str, rows: Vec<Row>) -> Option<u64> {
        let mut results = self.lock();
        let stored = results.get_mut(result_id)?;
        if !rows.is_empty() {
            Arc::make_mut(&mut stored.rows).extend(rows);
            let total = stored.rows.len();
            if let Some(order) = &mut stored.order {
                let sorted = order.len();
                Arc::make_mut(order).extend(sorted..total);
            }
        }
        Some(u64::try_from(stored.rows.len()).unwrap_or(u64::MAX))
    }

    /// The rows and columns a new sort of `result_id` reads, and its generation; `None` when the result is
    /// unknown. Any sort still running for it becomes stale.
    pub fn begin_sort(&self, result_id: &str) -> Option<SortSource> {
        let mut results = self.lock();
        let stored = results.get_mut(result_id)?;
        stored.sort_generation += 1;
        Some(SortSource {
            columns: Arc::clone(&stored.columns),
            rows: Arc::clone(&stored.rows),
            generation: stored.sort_generation,
        })
    }

    /// Shows the result in `order` (positions of the rows the sort read; `None` for the database's order) under
    /// `sort`, unless a newer sort began since `generation`. Rows appended while the sort ran follow the sorted
    /// ones. `None` when the result is unknown.
    pub fn finish_sort(
        &self,
        result_id: &str,
        generation: u64,
        sort: Vec<SortKey>,
        order: Option<Vec<usize>>,
    ) -> Option<()> {
        let mut results = self.lock();
        let stored = results.get_mut(result_id)?;
        if stored.sort_generation != generation {
            return Some(());
        }
        let total = stored.rows.len();
        stored.order = order.map(|mut order| {
            let sorted = order.len();
            order.extend(sorted..total);
            Arc::new(order)
        });
        stored.sort = sort;
        Some(())
    }

    /// The sort a result is shown in; empty when unsorted or unknown.
    pub fn sort_of(&self, result_id: &str) -> Vec<SortKey> {
        self.lock()
            .get(result_id)
            .map(|stored| stored.sort.clone())
            .unwrap_or_default()
    }

    /// The session a result belongs to; `None` when the result is unknown.
    pub fn session_of(&self, result_id: &str) -> Option<String> {
        self.lock()
            .get(result_id)
            .map(|stored| stored.session_id.clone())
    }

    /// The whole result, shared; `None` when the result is unknown.
    pub fn snapshot(&self, result_id: &str) -> Option<ResultSnapshot> {
        let results = self.lock();
        let stored = results.get(result_id)?;
        Some(ResultSnapshot {
            session_id: stored.session_id.clone(),
            columns: Arc::clone(&stored.columns),
            rows: Arc::clone(&stored.rows),
            order: stored.order.clone(),
        })
    }

    /// Frees one result. Unknown ids are ignored, so releasing twice is fine.
    pub fn release(&self, result_id: &str) {
        self.lock().remove(result_id);
    }

    /// Frees every result of a session.
    pub fn release_for_session(&self, session_id: &str) {
        self.lock()
            .retain(|_, stored| stored.session_id != session_id);
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Plain map operations only, so a poisoned lock still holds a consistent map.
    fn lock(&self) -> MutexGuard<'_, HashMap<String, StoredResult>> {
        self.results.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A session that closes or moves to another database frees its results.
impl SessionResource for ResultStore {
    fn release<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, ()> {
        self.release_for_session(session_id);
        Box::pin(async {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Cell, SortDirection};

    fn rows(count: i64) -> Vec<Row> {
        (0..count).map(|id| vec![Cell::Int(id)]).collect()
    }

    fn insert(store: &ResultStore, session_id: &str, rows: Vec<Row>) -> String {
        let charge = store.new_charge();
        store.insert(session_id, columns(), rows, charge)
    }

    fn columns() -> Vec<ColumnMeta> {
        vec![ColumnMeta {
            name: "id".into(),
            type_name: "int8".into(),
            nullable: None,
            is_primary_key: false,
            source: None,
        }]
    }

    #[test]
    fn a_snapshot_has_every_row_and_the_columns() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(250));

        let snapshot = store.snapshot(&id).unwrap();

        assert_eq!(snapshot.session_id, "s1");
        assert_eq!(snapshot.columns.len(), 1);
        assert_eq!(snapshot.rows.len(), 250);
    }

    #[test]
    fn appended_rows_follow_the_first_ones_and_leave_a_snapshot_as_it_was() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(3));
        let before = store.snapshot(&id).unwrap();

        assert_eq!(store.append(&id, rows(2)), Some(5));

        assert_eq!(before.rows.len(), 3);
        let page = store.page(&id, 0, None).unwrap();
        assert_eq!(page.rows.len(), 5);
        assert_eq!(page.rows[3], vec![Cell::Int(0)]);
        assert_eq!(store.append("result-9", rows(1)), None);
    }

    #[test]
    fn an_unknown_result_has_no_snapshot() {
        assert!(ResultStore::default().snapshot("result-9").is_none());
    }

    #[test]
    fn pages_hold_at_most_a_hundred_rows() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(250));

        let first = store.page(&id, 0, None).unwrap();
        let last = store.page(&id, 200, None).unwrap();

        assert_eq!(first.rows.len(), 100);
        assert!(first.has_more);
        assert_eq!(last.rows.len(), 50);
        assert!(!last.has_more);
    }

    #[test]
    fn a_smaller_page_size_is_honoured_and_a_bigger_one_is_clamped_to_500() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(250));

        let small = store.page(&id, 20, Some(10)).unwrap();
        let big = store.page(&id, 0, Some(1_000)).unwrap();
        let default = store.page(&id, 0, None).unwrap();

        assert_eq!(small.rows.len(), 10);
        assert_eq!(small.page_size, 10);
        assert!(small.has_more);
        assert_eq!(big.rows.len(), 250);
        assert_eq!(big.page_size, 500);
        assert_eq!(default.rows.len(), 100);
    }

    #[test]
    fn exactly_one_page_has_no_more() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(100));

        assert!(!store.page(&id, 0, None).unwrap().has_more);
    }

    #[test]
    fn an_offset_past_the_end_is_an_empty_page() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(10));

        let page = store.page(&id, 5_000, None).unwrap();

        assert!(page.rows.is_empty());
        assert!(!page.has_more);
        assert_eq!(page.offset, 5_000);
    }

    #[test]
    fn an_unknown_result_has_no_page() {
        assert!(ResultStore::default().page("result-9", 0, None).is_none());
    }

    #[test]
    fn release_frees_a_result_and_is_idempotent() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(3));

        store.release(&id);
        store.release(&id);

        assert!(store.page(&id, 0, None).is_none());
    }

    #[test]
    fn releasing_a_result_gives_its_memory_back() {
        let store = ResultStore::with_memory_budget(1_000);
        let charge = store.new_charge();
        assert!(charge.try_add(600));
        let id = store.insert("s1", columns(), rows(3), charge);
        assert!(!store.new_charge().try_add(600), "the budget is shared");

        store.release(&id);

        assert!(store.new_charge().try_add(1_000));
    }

    #[test]
    fn releasing_a_session_frees_only_its_results() {
        let store = ResultStore::default();
        insert(&store, "s1", rows(3));
        insert(&store, "s1", rows(3));
        let other = insert(&store, "s2", rows(3));

        store.release_for_session("s1");

        assert_eq!(store.len(), 1);
        assert!(store.page(&other, 0, None).is_some());
    }

    fn ids(rows: &[Row]) -> Vec<i64> {
        rows.iter()
            .map(|row| match row[0] {
                Cell::Int(id) => id,
                _ => -1,
            })
            .collect()
    }

    fn by_id(direction: SortDirection) -> Vec<SortKey> {
        vec![SortKey {
            column: "id".into(),
            direction,
        }]
    }

    /// Sorts `id` descending by hand: the positions of `rows(count)` from last to first.
    fn sort_descending(store: &ResultStore, id: &str, count: usize) {
        let source = store.begin_sort(id).unwrap();
        let order = (0..count).rev().collect();
        store
            .finish_sort(
                id,
                source.generation,
                by_id(SortDirection::Desc),
                Some(order),
            )
            .unwrap();
    }

    #[test]
    fn pages_of_a_sorted_result_follow_the_sort() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(250));
        sort_descending(&store, &id, 250);

        let first = store.page(&id, 0, Some(3)).unwrap();
        let last = store.page(&id, 248, Some(3)).unwrap();

        assert_eq!(ids(&first.rows), [249, 248, 247]);
        assert!(first.has_more);
        assert_eq!(ids(&last.rows), [1, 0]);
        assert!(!last.has_more);
        assert_eq!(store.sort_of(&id), by_id(SortDirection::Desc));
    }

    #[test]
    fn clearing_the_sort_brings_back_the_database_order() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(5));
        sort_descending(&store, &id, 5);

        let source = store.begin_sort(&id).unwrap();
        store
            .finish_sort(&id, source.generation, Vec::new(), None)
            .unwrap();

        assert_eq!(
            ids(&store.page(&id, 0, None).unwrap().rows),
            [0, 1, 2, 3, 4]
        );
        assert!(store.sort_of(&id).is_empty());
    }

    #[test]
    fn rows_appended_to_a_sorted_result_follow_the_sorted_ones() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(3));
        sort_descending(&store, &id, 3);

        store.append(&id, vec![vec![Cell::Int(7)], vec![Cell::Int(8)]]);

        assert_eq!(
            ids(&store.page(&id, 0, None).unwrap().rows),
            [2, 1, 0, 7, 8]
        );
    }

    #[test]
    fn rows_appended_while_a_sort_runs_follow_the_sorted_ones() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(3));
        let source = store.begin_sort(&id).unwrap();

        store.append(&id, vec![vec![Cell::Int(7)]]);
        store
            .finish_sort(
                &id,
                source.generation,
                by_id(SortDirection::Desc),
                Some(vec![2, 1, 0]),
            )
            .unwrap();

        assert_eq!(ids(&store.page(&id, 0, None).unwrap().rows), [2, 1, 0, 7]);
    }

    #[test]
    fn a_sort_that_finishes_after_a_newer_one_began_is_dropped() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(3));
        let stale = store.begin_sort(&id).unwrap();
        let newer = store.begin_sort(&id).unwrap();

        store
            .finish_sort(&id, newer.generation, Vec::new(), None)
            .unwrap();
        store
            .finish_sort(
                &id,
                stale.generation,
                by_id(SortDirection::Desc),
                Some(vec![2, 1, 0]),
            )
            .unwrap();

        assert_eq!(ids(&store.page(&id, 0, None).unwrap().rows), [0, 1, 2]);
        assert!(store.sort_of(&id).is_empty());
    }

    #[test]
    fn a_snapshot_shows_the_rows_in_the_sorted_order() {
        let store = ResultStore::default();
        let id = insert(&store, "s1", rows(3));
        sort_descending(&store, &id, 3);

        let snapshot = store.snapshot(&id).unwrap();

        assert_eq!(
            ids(&snapshot
                .visible_rows()
                .into_iter()
                .cloned()
                .collect::<Vec<_>>()),
            [2, 1, 0]
        );
    }

    #[test]
    fn an_unknown_result_cannot_be_sorted() {
        let store = ResultStore::default();

        assert!(store.begin_sort("result-9").is_none());
        assert!(store.finish_sort("result-9", 1, Vec::new(), None).is_none());
    }
}
