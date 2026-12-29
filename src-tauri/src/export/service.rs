//! Exporting a result: rows already in memory (a buffered result, or rows the frontend holds) to the
//! clipboard or a file, and a query or a whole table run again and streamed straight into a file.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::domain::{Cell, ColumnMeta, DriverError, EngineKind, Row, TableView};
use crate::drivers::Session;
use crate::export::{
    AtomicFile, ExportError, ExportFormat, ExportOptions, ExportOutput, ExportSink, Exporter,
    exporter_for,
};

use crate::sessions::{SessionError, SessionPool, StatementRunner};
use crate::sessions::{TableTarget, select_all_sql};

/// What to export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ExportSource {
    /// Rows of a buffered result (an editor query), from memory. `columns` picks columns by index, in the
    /// given order; `None` is every column.
    Result {
        result_id: String,
        scope: ResultScope,
        #[serde(default)]
        columns: Option<Vec<u64>>,
    },
    /// Rows the frontend holds: a table page or a selection of it. The session sets the SQL dialect.
    Rows {
        session_id: String,
        columns: Vec<ColumnMeta>,
        rows: Vec<Row>,
    },
    /// Runs the query again and streams every row, with no cap. Files only.
    Query { session_id: String, sql: String },
    /// Every row of a table view (`SELECT *` with the tab's filter and sort, then its primary key, no
    /// limit). Files only. A missing `view` is the whole table.
    Table {
        session_id: String,
        schema: String,
        table: String,
        #[serde(default)]
        view: TableView,
    },
}

/// Which rows of a buffered result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ResultScope {
    /// The rows of one page; a page past the end is empty.
    Page { offset: u64, size: u64 },
    /// Every buffered row (up to the buffer cap).
    All,
    /// These rows, by index from 0, in the given order.
    Rows { indices: Vec<u64> },
}

/// Why an export failed.
#[derive(Debug, thiserror::Error)]
pub enum ExportServiceError {
    #[error(transparent)]
    Session(#[from] SessionError),
    #[error(transparent)]
    Driver(#[from] DriverError),
    #[error(transparent)]
    Export(#[from] ExportError),
}

/// The export as text, for the clipboard. Only rows already in memory: a source that would run the query
/// again is rejected, and so is a binary format.
pub fn export_to_string(
    pool: &SessionPool,
    runner: &StatementRunner,
    source: &ExportSource,
    format: ExportFormat,
    options: &ExportOptions,
) -> Result<String, ExportServiceError> {
    if !format.is_text() {
        return Err(ExportError::NotText { format }.into());
    }
    // A byte order mark belongs at the start of a file, not in pasted text.
    let options = ExportOptions {
        byte_order_mark: false,
        ..options.clone()
    };
    let mut out: Vec<u8> = Vec::new();
    export_loaded(pool, runner, source, format, &options, &mut out)?;
    String::from_utf8(out).map_err(|_| {
        ExportServiceError::from(ExportError::WriteFailed {
            message: "the export is not valid UTF-8".to_owned(),
        })
    })
}

/// Writes the export to `path` atomically: to a temp file next to it, renamed over it once complete, so a
/// failed or cancelled export leaves no partial file. Re-runs report `progress` (rows written so far) and
/// stop on `cancel_statement` like any statement. Returns the rows written.
pub async fn export_to_file(
    pool: &SessionPool,
    runner: &StatementRunner,
    source: &ExportSource,
    format: ExportFormat,
    options: &ExportOptions,
    path: &Path,
    progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<u64, ExportServiceError> {
    let mut file = AtomicFile::create(path)?;
    let rows_written = match source {
        ExportSource::Query { session_id, sql } => {
            let exclusive = pool.exclusive(session_id).await?;
            let mut exporter = exporter_for(format, options, exclusive.engine)?;
            export_query(
                &*exclusive.session,
                sql,
                &mut *exporter,
                file.writer(),
                progress,
            )
            .await?
        }
        ExportSource::Table {
            session_id,
            schema,
            table,
            view,
        } => {
            let exclusive = pool.exclusive(session_id).await?;
            let mut exporter = exporter_for(format, options, exclusive.engine)?;
            export_table(
                &*exclusive.session,
                exclusive.engine,
                TableTarget {
                    schema,
                    table,
                    view,
                },
                &mut *exporter,
                file.writer(),
                progress,
            )
            .await?
        }
        ExportSource::Result { .. } | ExportSource::Rows { .. } => {
            export_loaded(pool, runner, source, format, options, file.writer())?
        }
    };
    file.commit()?;
    Ok(rows_written)
}

/// Runs `sql` and streams every row through `exporter` into `out` as it arrives. A write error stops the
/// statement and is returned instead of the driver's; a cancel returns `DriverError::Cancelled`.
pub async fn export_query(
    session: &dyn Session,
    sql: &str,
    exporter: &mut dyn Exporter,
    out: &mut ExportOutput,
    progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<u64, ExportServiceError> {
    let sink = ExportSink::new(exporter, out, progress);
    let result = session.execute(sql, &[], &sink).await;
    if let Some(error) = sink.take_error() {
        return Err(error.into());
    }
    result?;
    Ok(sink.finish()?)
}

/// Streams every row of a table view, in the order its pages use, through `exporter` into `out`.
pub async fn export_table(
    session: &dyn Session,
    engine: EngineKind,
    target: TableTarget<'_>,
    exporter: &mut dyn Exporter,
    out: &mut ExportOutput,
    progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<u64, ExportServiceError> {
    let TableTarget {
        schema,
        table,
        view,
    } = target;
    let columns = session.columns(schema, table).await?;
    let (sql, _) = select_all_sql(engine, schema, table, &columns, view)?;
    export_query(session, &sql, exporter, out, progress).await
}

/// Exports rows that are already in memory; a re-run source is [`ExportError::NeedsLoadedRows`].
fn export_loaded(
    pool: &SessionPool,
    runner: &StatementRunner,
    source: &ExportSource,
    format: ExportFormat,
    options: &ExportOptions,
    out: &mut ExportOutput,
) -> Result<u64, ExportServiceError> {
    match source {
        ExportSource::Result {
            result_id,
            scope,
            columns,
        } => {
            let (engine, snapshot) = runner.result_snapshot(result_id)?;
            // Scopes count rows as the grid shows them, so a sorted result exports in its sorted order.
            let rows = select_rows(&snapshot.visible_rows(), scope)?;
            let picks = column_picks(columns.as_deref(), snapshot.columns.len())?;
            let mut exporter = exporter_for(format, options, engine)?;
            Ok(write_rows(
                &mut *exporter,
                out,
                &snapshot.columns,
                &rows,
                picks.as_deref(),
            )?)
        }
        ExportSource::Rows {
            session_id,
            columns,
            rows,
        } => {
            let engine = pool.engine(session_id)?;
            let mut exporter = exporter_for(format, options, engine)?;
            let rows: Vec<&Row> = rows.iter().collect();
            Ok(write_rows(&mut *exporter, out, columns, &rows, None)?)
        }
        ExportSource::Query { .. } | ExportSource::Table { .. } => {
            Err(ExportError::NeedsLoadedRows.into())
        }
    }
}

/// The rows of `scope`, borrowed from the result, out of its rows in the order the grid shows them.
fn select_rows<'a>(rows: &[&'a Row], scope: &ResultScope) -> Result<Vec<&'a Row>, ExportError> {
    match scope {
        ResultScope::All => Ok(rows.to_vec()),
        ResultScope::Page { offset, size } => {
            let start = usize::try_from(*offset).map_or(rows.len(), |start| start.min(rows.len()));
            let size = usize::try_from(*size).unwrap_or(usize::MAX);
            Ok(rows[start..].iter().take(size).copied().collect())
        }
        ResultScope::Rows { indices } => indices
            .iter()
            .map(|&index| {
                usize::try_from(index)
                    .ok()
                    .and_then(|position| rows.get(position).copied())
                    .ok_or(ExportError::RowOutOfRange { index })
            })
            .collect(),
    }
}

/// Column indices checked against the result's width; `None` keeps every column.
fn column_picks(picks: Option<&[u64]>, width: usize) -> Result<Option<Vec<usize>>, ExportError> {
    let Some(picks) = picks else {
        return Ok(None);
    };
    picks
        .iter()
        .map(|&index| {
            usize::try_from(index)
                .ok()
                .filter(|&position| position < width)
                .ok_or(ExportError::ColumnOutOfRange { index })
        })
        .collect::<Result<Vec<usize>, ExportError>>()
        .map(Some)
}

/// Feeds `rows` (only the `picks` columns, when given) through `exporter`.
fn write_rows(
    exporter: &mut dyn Exporter,
    out: &mut ExportOutput,
    columns: &[ColumnMeta],
    rows: &[&Row],
    picks: Option<&[usize]>,
) -> Result<u64, ExportError> {
    let Some(picks) = picks else {
        exporter.begin(out, columns)?;
        for row in rows {
            exporter.row(out, row)?;
        }
        exporter.finish(out)?;
        return Ok(u64::try_from(rows.len()).unwrap_or(u64::MAX));
    };
    let picked_columns: Vec<ColumnMeta> = picks.iter().map(|&col| columns[col].clone()).collect();
    exporter.begin(out, &picked_columns)?;
    for row in rows {
        let picked: Vec<Cell> = picks
            .iter()
            .map(|&col| row.get(col).cloned().unwrap_or(Cell::Null))
            .collect();
        exporter.row(out, &picked)?;
    }
    exporter.finish(out)?;
    Ok(u64::try_from(rows.len()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::connections::ConnectionService;
    use crate::connections::ConnectionStore;
    use crate::domain::{ConnectionConfig, SortDirection, SortKey, TlsMode};
    use crate::drivers::DriverRegistry;
    use crate::drivers::contract::RecordingSink;
    use crate::drivers::fake::{FakeConnector, FakeSession};
    use crate::edits::TableRef;
    use crate::export::CsvExporter;
    use crate::secrets::{InMemorySecretStore, SecretStore};
    use crate::sessions::SessionServices;

    /// A session service over the fake driver (5 rows of `(id, name)`, batches of 2) with a buffer cap of
    /// 3 rows, so a buffered result is truncated and only a re-run sees every row.
    struct Fixture {
        dir: tempfile::TempDir,
        sessions: SessionServices,
        session_id: String,
    }

    impl Fixture {
        async fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let connections = Arc::new(ConnectionStore::new(dir.path().join("connections.json")));
            let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
            ConnectionService::new(&connections, &*secrets)
                .save_connection(
                    ConnectionConfig {
                        id: "c1".into(),
                        name: "Local".into(),
                        engine: EngineKind::Postgres,
                        host: "localhost".into(),
                        port: 5432,
                        user: "app".into(),
                        database: None,
                        tls: TlsMode::default(),
                        ca_file: None,
                        client_certificate: None,
                        secret_ref: None,
                        ssh: None,
                        query_timeout_seconds: None,
                        read_only: false,
                    },
                    None,
                    None,
                )
                .unwrap();
            let mut registry = DriverRegistry::default();
            registry.register(Arc::new(FakeConnector::new(EngineKind::Postgres)));
            let sessions = SessionServices::builder(Arc::new(registry), connections, secrets)
                .with_result_cap(3)
                .build();
            let session_id = sessions.pool.open("c1").await.unwrap();
            Self {
                dir,
                sessions,
                session_id,
            }
        }

        /// Runs a query into the buffer and returns the result id.
        async fn buffered(&self) -> String {
            self.sessions
                .runner
                .run(
                    &self.session_id,
                    "select * from items",
                    &[],
                    None,
                    Arc::new(RecordingSink::default()),
                    Arc::new(|_| {}),
                )
                .await
                .unwrap()
                .result_id
        }

        fn copy(&self, source: &ExportSource) -> Result<String, ExportServiceError> {
            export_to_string(
                &self.sessions.pool,
                &self.sessions.runner,
                source,
                ExportFormat::Csv,
                &ExportOptions::default(),
            )
        }

        fn path(&self, name: &str) -> std::path::PathBuf {
            self.dir.path().join(name)
        }

        /// The files in the fixture's folder besides the connections file.
        fn exported_files(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(self.dir.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name != "connections.json")
                .collect();
            names.sort();
            names
        }
    }

    fn result(result_id: &str, scope: ResultScope) -> ExportSource {
        ExportSource::Result {
            result_id: result_id.to_owned(),
            scope,
            columns: None,
        }
    }

    fn query(fx: &Fixture) -> ExportSource {
        ExportSource::Query {
            session_id: fx.session_id.clone(),
            sql: "select * from items".into(),
        }
    }

    #[tokio::test]
    async fn the_page_scope_copies_only_that_page() {
        let fx = Fixture::new().await;
        let id = fx.buffered().await;

        let text = fx
            .copy(&result(&id, ResultScope::Page { offset: 1, size: 1 }))
            .unwrap();

        assert_eq!(text, "id,name\r\n2,row 2\r\n");
    }

    #[tokio::test]
    async fn a_page_past_the_end_is_only_the_header() {
        let fx = Fixture::new().await;
        let id = fx.buffered().await;

        let text = fx
            .copy(&result(
                &id,
                ResultScope::Page {
                    offset: 50,
                    size: 100,
                },
            ))
            .unwrap();

        assert_eq!(text, "id,name\r\n");
    }

    #[tokio::test]
    async fn the_all_scope_copies_every_buffered_row_up_to_the_cap() {
        let fx = Fixture::new().await;
        let id = fx.buffered().await;

        let text = fx.copy(&result(&id, ResultScope::All)).unwrap();

        assert_eq!(text, "id,name\r\n1,row 1\r\n2,row 2\r\n3,row 3\r\n");
    }

    #[tokio::test]
    async fn a_selection_copies_its_rows_and_columns_in_the_given_order() {
        let fx = Fixture::new().await;
        let id = fx.buffered().await;
        let source = ExportSource::Result {
            result_id: id,
            scope: ResultScope::Rows {
                indices: vec![2, 0],
            },
            columns: Some(vec![1]),
        };

        let text = fx.copy(&source).unwrap();

        assert_eq!(text, "name\r\nrow 3\r\nrow 1\r\n");
    }

    #[tokio::test]
    async fn a_selected_row_outside_the_result_is_an_error() {
        let fx = Fixture::new().await;
        let id = fx.buffered().await;

        let result = fx.copy(&result(&id, ResultScope::Rows { indices: vec![3] }));

        assert!(matches!(
            result,
            Err(ExportServiceError::Export(ExportError::RowOutOfRange {
                index: 3
            }))
        ));
    }

    #[tokio::test]
    async fn a_selected_column_outside_the_result_is_an_error() {
        let fx = Fixture::new().await;
        let id = fx.buffered().await;
        let source = ExportSource::Result {
            result_id: id,
            scope: ResultScope::All,
            columns: Some(vec![0, 2]),
        };

        assert!(matches!(
            fx.copy(&source),
            Err(ExportServiceError::Export(ExportError::ColumnOutOfRange {
                index: 2
            }))
        ));
    }

    #[tokio::test]
    async fn an_unknown_result_is_result_not_found() {
        let fx = Fixture::new().await;

        let result = fx.copy(&result("result-404", ResultScope::All));

        assert!(matches!(
            result,
            Err(ExportServiceError::Session(
                SessionError::ResultNotFound { .. }
            ))
        ));
    }

    #[tokio::test]
    async fn rows_sent_by_the_frontend_are_copied_as_they_are() {
        let fx = Fixture::new().await;
        let source = ExportSource::Rows {
            session_id: fx.session_id.clone(),
            columns: vec![ColumnMeta {
                name: "n".into(),
                type_name: "int4".into(),
                nullable: None,
                is_primary_key: false,
                source: None,
            }],
            rows: vec![vec![Cell::Int(7)], vec![Cell::Null]],
        };

        assert_eq!(fx.copy(&source).unwrap(), "n\r\n7\r\n\r\n");
    }

    #[tokio::test]
    async fn the_clipboard_never_gets_a_byte_order_mark() {
        let fx = Fixture::new().await;
        let source = ExportSource::Rows {
            session_id: fx.session_id.clone(),
            columns: vec![ColumnMeta {
                name: "n".into(),
                type_name: "int4".into(),
                nullable: None,
                is_primary_key: false,
                source: None,
            }],
            rows: vec![vec![Cell::Int(7)]],
        };
        let options = ExportOptions {
            byte_order_mark: true,
            ..ExportOptions::default()
        };

        let text = export_to_string(
            &fx.sessions.pool,
            &fx.sessions.runner,
            &source,
            ExportFormat::Csv,
            &options,
        )
        .unwrap();

        assert_eq!(text, "n\r\n7\r\n");
    }

    #[tokio::test]
    async fn the_clipboard_never_runs_the_query_again() {
        let fx = Fixture::new().await;

        assert!(matches!(
            fx.copy(&query(&fx)),
            Err(ExportServiceError::Export(ExportError::NeedsLoadedRows))
        ));
    }

    #[tokio::test]
    async fn excel_cannot_be_copied_as_text() {
        let fx = Fixture::new().await;
        let id = fx.buffered().await;

        let result = export_to_string(
            &fx.sessions.pool,
            &fx.sessions.runner,
            &result(&id, ResultScope::All),
            ExportFormat::Xlsx,
            &ExportOptions::default(),
        );

        assert!(matches!(
            result,
            Err(ExportServiceError::Export(ExportError::NotText { .. }))
        ));
    }

    #[tokio::test]
    async fn sql_insert_quotes_for_the_session_engine() {
        let fx = Fixture::new().await;
        let id = fx.buffered().await;
        let options = ExportOptions {
            table: TableRef {
                schema: None,
                table: "items".into(),
            },
            ..ExportOptions::default()
        };

        let text = export_to_string(
            &fx.sessions.pool,
            &fx.sessions.runner,
            &result(&id, ResultScope::Page { offset: 0, size: 1 }),
            ExportFormat::Sql,
            &options,
        )
        .unwrap();

        assert_eq!(
            text,
            "INSERT INTO \"items\" (\"id\", \"name\") VALUES\n  (1, 'row 1');\n"
        );
    }

    #[tokio::test]
    async fn a_buffered_result_is_saved_to_a_file() {
        let fx = Fixture::new().await;
        let id = fx.buffered().await;
        let path = fx.path("items.csv");

        let written = export_to_file(
            &fx.sessions.pool,
            &fx.sessions.runner,
            &result(&id, ResultScope::All),
            ExportFormat::Csv,
            &ExportOptions::default(),
            &path,
            &|_| {},
        )
        .await
        .unwrap();

        assert_eq!(written, 3);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "id,name\r\n1,row 1\r\n2,row 2\r\n3,row 3\r\n"
        );
    }

    #[tokio::test]
    async fn running_the_query_again_writes_every_row_past_the_buffer_cap() {
        let fx = Fixture::new().await;
        let path = fx.path("all.jsonl");

        let written = export_to_file(
            &fx.sessions.pool,
            &fx.sessions.runner,
            &query(&fx),
            ExportFormat::JsonLines,
            &ExportOptions::default(),
            &path,
            &|_| {},
        )
        .await
        .unwrap();

        assert_eq!(written, 5, "the buffer holds 3, the re-run streams all 5");
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 5);
        assert_eq!(text.lines().last(), Some(r#"{"id":5,"name":"row 5"}"#));
    }

    #[tokio::test]
    async fn exporting_a_table_selects_every_row_of_its_view() {
        let session = FakeSession::with_rows(5, 2);
        let mut exporter = CsvExporter::new(&ExportOptions::default());
        let mut out: Vec<u8> = Vec::new();
        let view = TableView {
            sort: vec![SortKey {
                column: "name".into(),
                direction: SortDirection::Desc,
            }],
            filter: Some("id > 0".into()),
        };

        let written = export_table(
            &session,
            EngineKind::Postgres,
            TableTarget {
                schema: "public",
                table: "items",
                view: &view,
            },
            &mut exporter,
            &mut out,
            &|_| {},
        )
        .await
        .unwrap();

        assert_eq!(written, 5);
        assert_eq!(
            session.executed(),
            vec![
                "SELECT * FROM \"public\".\"items\" WHERE (\nid > 0\n) ORDER BY \"name\" DESC, \"id\""
            ]
        );
        assert!(String::from_utf8(out).unwrap().ends_with("5,row 5\r\n"));
    }

    #[tokio::test]
    async fn a_long_re_run_reports_progress() {
        let session = FakeSession::with_rows(2_500, 500);
        let mut exporter = CsvExporter::new(&ExportOptions::default());
        let mut out: Vec<u8> = Vec::new();
        let last = AtomicU64::new(0);
        let progress = |written: u64| last.store(written, Ordering::SeqCst);

        export_query(
            &session,
            "select * from items",
            &mut exporter,
            &mut out,
            &progress,
        )
        .await
        .unwrap();

        assert_eq!(last.load(Ordering::SeqCst), 2_000);
    }

    #[tokio::test]
    async fn cancelling_a_re_run_fails_it_and_leaves_no_file() {
        let fx = Fixture::new().await;
        let path = fx.path("cancelled.csv");
        let source = query(&fx);
        let options = ExportOptions::default();
        let no_progress = |_: u64| {};

        // The fake yields between batches, so the cancel lands while the rows stream.
        let (result, cancelled) = tokio::join!(
            export_to_file(
                &fx.sessions.pool,
                &fx.sessions.runner,
                &source,
                ExportFormat::Csv,
                &options,
                &path,
                &no_progress,
            ),
            async {
                tokio::task::yield_now().await;
                fx.sessions.pool.cancel(&fx.session_id).await
            }
        );

        cancelled.unwrap();
        assert!(matches!(
            result,
            Err(ExportServiceError::Driver(DriverError::Cancelled))
        ));
        assert!(fx.exported_files().is_empty(), "{:?}", fx.exported_files());
    }

    #[tokio::test]
    async fn a_failed_export_keeps_the_file_that_was_there() {
        let fx = Fixture::new().await;
        let path = fx.path("keep.csv");
        std::fs::write(&path, "old").unwrap();

        let result = export_to_file(
            &fx.sessions.pool,
            &fx.sessions.runner,
            &result("result-404", ResultScope::All),
            ExportFormat::Csv,
            &ExportOptions::default(),
            &path,
            &|_| {},
        )
        .await;

        assert!(result.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(fx.exported_files(), vec!["keep.csv"]);
    }
}
