//! Running a data search: one table after another on the session it is given, each with its own time limit,
//! reporting each table as it goes so the window shows matches before the search ends.

use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::dialects::engine_dialect;
use crate::domain::{Cell, ColumnMeta, DriverError, EngineKind, Row};
use crate::drivers::{BatchSink, Session, SinkFlow};

use super::condition::match_condition;
use super::types::{SearchEvent, SearchRequest, SearchSummary, SearchTable, SkipReason};

/// The most matching rows counted in one table; past it the table reports "more". Counting stops there, so
/// a value found in millions of rows costs no more than one found in a thousand.
pub const COUNT_CAP: u64 = 1000;

/// What searching one table found.
enum TableOutcome {
    /// No column of the table can hold the value, or no row does.
    Nothing,
    Matched {
        rows: u64,
        more: bool,
        filter: String,
    },
}

/// Searches `request`'s tables on `session` (an `engine` one), in order, sending what each one found to
/// `progress`. Setting `cancelled` (and cancelling the session's statement) stops it before the next table;
/// it then ends with `stopped`. A table that times out or fails is reported and skipped; a lost connection
/// ends the search with its error.
pub async fn search_tables(
    session: &dyn Session,
    engine: EngineKind,
    request: &SearchRequest,
    cancelled: &AtomicBool,
    progress: &(dyn Fn(SearchEvent) + Sync),
) -> Result<SearchSummary, DriverError> {
    let total = request.tables.len();
    let timeout = Duration::from_secs(request.table_timeout_seconds.max(1));
    let mut summary = SearchSummary {
        searched: 0,
        matched: 0,
        stopped: false,
    };
    for (index, table) in request.tables.iter().enumerate() {
        if cancelled.load(Ordering::SeqCst) {
            return Ok(SearchSummary {
                stopped: true,
                ..summary
            });
        }
        progress(SearchEvent::Searching {
            table: table.clone(),
            index,
            total,
        });
        match search_table(session, engine, request, table, timeout).await {
            Ok(TableOutcome::Nothing) => summary.searched += 1,
            Ok(TableOutcome::Matched { rows, more, filter }) => {
                summary.searched += 1;
                summary.matched += 1;
                progress(SearchEvent::Matched {
                    table: table.clone(),
                    rows,
                    more,
                    filter,
                });
            }
            Err(_) if cancelled.load(Ordering::SeqCst) => {
                return Ok(SearchSummary {
                    stopped: true,
                    ..summary
                });
            }
            Err(error @ DriverError::ConnectionLost { .. }) => return Err(error),
            Err(error) => progress(SearchEvent::Skipped {
                table: table.clone(),
                reason: skip_reason(error),
            }),
        }
    }
    Ok(summary)
}

async fn search_table(
    session: &dyn Session,
    engine: EngineKind,
    request: &SearchRequest,
    table: &SearchTable,
    timeout: Duration,
) -> Result<TableOutcome, DriverError> {
    let columns = session.columns(&table.schema, &table.table).await?;
    let Some(filter) = match_condition(engine, &columns, &request.options) else {
        return Ok(TableOutcome::Nothing);
    };
    let sql = count_sql(engine, table, &filter);
    let sink = FirstCell::default();
    session
        .execute_with_timeout(&sql, &[], &sink, Some(timeout))
        .await?;
    let counted = sink.count();
    if counted == 0 {
        return Ok(TableOutcome::Nothing);
    }
    Ok(TableOutcome::Matched {
        rows: counted.min(COUNT_CAP),
        more: counted > COUNT_CAP,
        filter,
    })
}

/// Counts the matching rows up to one past [`COUNT_CAP`], so the server stops reading once it has enough.
fn count_sql(engine: EngineKind, table: &SearchTable, filter: &str) -> String {
    let dialect = engine_dialect(engine).statements;
    let name = format!(
        "{}.{}",
        dialect.quote_identifier(&table.schema),
        dialect.quote_identifier(&table.table)
    );
    let limit = COUNT_CAP + 1;
    format!(
        "SELECT COUNT(*) FROM (SELECT 1 AS found FROM {name} WHERE {filter} LIMIT {limit}) AS matched"
    )
}

fn skip_reason(error: DriverError) -> SkipReason {
    match error {
        DriverError::TimedOut { seconds } => SkipReason::TimedOut { seconds },
        error => SkipReason::Failed { error },
    }
}

/// Keeps the first cell of a one-row result, the count.
#[derive(Default)]
struct FirstCell {
    cell: Mutex<Option<Cell>>,
}

impl FirstCell {
    /// The count read, 0 when there was none or it was no number.
    fn count(&self) -> u64 {
        let cell = self.cell.lock().unwrap_or_else(PoisonError::into_inner);
        match cell.as_ref() {
            Some(Cell::Int(count)) => u64::try_from(*count).unwrap_or_default(),
            Some(Cell::Decimal(text) | Cell::Text(text)) => text.trim().parse().unwrap_or_default(),
            _ => 0,
        }
    }
}

impl BatchSink for FirstCell {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        let first = rows
            .into_iter()
            .next()
            .and_then(|row| row.into_iter().next());
        let mut cell = self.cell.lock().unwrap_or_else(PoisonError::into_inner);
        if cell.is_none() {
            *cell = first;
        }
        Ok(SinkFlow::Continue)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::data_search::{MatchMode, SearchOptions};
    use crate::drivers::fake::FakeSession;

    fn request(tables: &[(&str, &str)]) -> SearchRequest {
        SearchRequest {
            options: SearchOptions {
                value: "row".into(),
                mode: MatchMode::Contains,
                numbers: false,
                uuids: false,
            },
            tables: tables
                .iter()
                .map(|(schema, table)| SearchTable {
                    schema: (*schema).into(),
                    table: (*table).into(),
                })
                .collect(),
            table_timeout_seconds: 5,
        }
    }

    async fn run(
        session: &FakeSession,
        request: &SearchRequest,
        cancelled: &AtomicBool,
    ) -> (Result<SearchSummary, DriverError>, Vec<SearchEvent>) {
        let events = Mutex::new(Vec::new());
        let progress = |event| events.lock().unwrap().push(event);
        let result =
            search_tables(session, EngineKind::Postgres, request, cancelled, &progress).await;
        (result, events.into_inner().unwrap())
    }

    #[tokio::test]
    async fn a_matching_table_reports_its_count_and_the_filter_for_its_tab() {
        let session = FakeSession::with_rows(3, 10);

        let (result, events) = run(
            &session,
            &request(&[("public", "items")]),
            &AtomicBool::new(false),
        )
        .await;

        assert_eq!(
            result.unwrap(),
            SearchSummary {
                searched: 1,
                matched: 1,
                stopped: false
            }
        );
        assert_eq!(
            events.last(),
            Some(&SearchEvent::Matched {
                table: SearchTable {
                    schema: "public".into(),
                    table: "items".into()
                },
                rows: 3,
                more: false,
                filter: "\"name\" ILIKE '%row%' ESCAPE '!'".into(),
            })
        );
        assert_eq!(
            session.executed(),
            [
                "SELECT COUNT(*) FROM (SELECT 1 AS found FROM \"public\".\"items\" WHERE \"name\" ILIKE '%row%' ESCAPE '!' LIMIT 1001) AS matched"
            ]
        );
        assert_eq!(session.timeouts(), [Some(Duration::from_secs(5))]);
    }

    #[tokio::test]
    async fn past_the_cap_a_table_reports_more_rows() {
        let session = FakeSession::with_rows(1001, 10);

        let (_, events) = run(
            &session,
            &request(&[("public", "items")]),
            &AtomicBool::new(false),
        )
        .await;

        assert!(matches!(
            events.last(),
            Some(SearchEvent::Matched {
                rows: 1000,
                more: true,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_table_that_fails_is_skipped_and_the_search_goes_on() {
        let session = FakeSession::with_rows(2, 10);
        let tables = request(&[("public", "gone"), ("public", "items")]);

        let (result, events) = run(&session, &tables, &AtomicBool::new(false)).await;

        assert_eq!(result.unwrap().matched, 1);
        assert!(matches!(
            &events[1],
            SearchEvent::Skipped {
                reason: SkipReason::Failed { .. },
                ..
            }
        ));
    }

    #[tokio::test]
    async fn no_matching_rows_reports_nothing_for_the_table() {
        let session = FakeSession::with_rows(0, 10);

        let (result, events) = run(
            &session,
            &request(&[("public", "items")]),
            &AtomicBool::new(false),
        )
        .await;

        assert_eq!(result.unwrap().searched, 1);
        assert_eq!(events.len(), 1);
    }

    #[tokio::test]
    async fn a_stopped_search_ends_before_its_next_table() {
        let session = FakeSession::with_rows(2, 10);

        let (result, events) = run(
            &session,
            &request(&[("public", "items")]),
            &AtomicBool::new(true),
        )
        .await;

        assert!(result.unwrap().stopped);
        assert!(events.is_empty());
        assert!(session.executed().is_empty());
    }
}
