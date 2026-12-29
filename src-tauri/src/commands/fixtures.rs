//! Wire fixtures: one JSON file per IPC type under `src/app/core/ipc/testing/fixtures/`, holding a sample
//! of every variant as Rust serializes it. The TypeScript tests check their types against these files, so
//! a change to the Rust wire format fails a test on one side or the other.
//!
//! A missing file is written. An existing file must match exactly; after a deliberate wire change, run
//! `OXBOW_UPDATE_FIXTURES=1 cargo test fixtures` and update the TypeScript types in the same change.

use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{
    ApplyEditsResult, CommandError, CommandFailure, ExportEvent, ExportFileResult, ImportEvent,
    QueryEvent,
};
use crate::admin::{
    AdminOptions, AdminRefusal, DatabaseChange, GrantScope, ProcessList, ScopeKind,
    ScopePrivileges, ServerProcess, ServerUser, UserChange, UserGrant, UserRef,
};
use crate::connections::ConnectionServiceError;
use crate::connections::ConnectionStoreError;
use crate::ddl::{ColumnDef, DdlError, DdlStatement, SchemaChange};
use crate::definitions::{DefinitionOutcome, DefinitionRefusal};
use crate::domain::{
    Cell, CheckConstraint, ClientCertificate, ColumnIdentity, ColumnMeta, ColumnSource,
    ConnectionConfig, DiagramLayout, DiagramTable, DriverError, EngineKind, EnumTypeInfo,
    EventInfo, ForeignKey, GeneratedColumn, PrimaryKey, QuerySummary, ReferentialAction,
    RoutineInfo, RoutineKind, SchemaDiagram, SchemaNode, SchemaObjects, SchemaTree, SequenceInfo,
    ServerMessage, SortDirection, SortKey, SshAuth, SshTunnelConfig, StructureColumn, TableIndex,
    TableKind, TableNode, TablePosition, TableStructure, TableTrigger, TableView, TlsMode,
    TriggerEvent, TriggerTiming, UniqueConstraint, UnreachableReason,
};
use crate::edits::{EditError, PendingChange, TableRef};
use crate::export::{CsvDelimiter, ExportError, ExportFormat, ExportOptions};
use crate::export::{ExportSource, ResultScope};
use crate::history::HistoryEntry;
use crate::history::HistoryError;
use crate::import::ImportSummary;
use crate::import::{
    ColumnMapping, ImportError, ImportFormat, ImportOptions, ImportPreview, ImportTarget,
    NewTableColumn, PreviewColumn, Separator, TextEncoding, ValueKind,
};
use crate::mcp::commands::{AccountFolderStatus, AppRegistration, McpConnectionRow, McpStatus};
use crate::mcp::{
    AccountClient, ActivityEntry, ActivityResult, ChangeProposal, ChangesAccess, ConnectionAccess,
    HiddenColumn, HiddenObjects, HiddenTable, McpApp, QueryAccess, QueryDraft, Registration,
    ScriptSummary,
};
use crate::saved_queries::SavedQueryError;
use crate::saved_queries::{OpenTab, OpenTabs, QueryFolder, SavedQuery};
use crate::secrets::SecretError;
use crate::sessions::{
    BrowseResult, EditTarget, FetchMoreResult, FetchedPage, KeyRow, RunResult, TableRowCount,
    TransactionEvent, TransactionRefusal, TransactionState,
};
use crate::sql::{
    Catalog, CatalogTable, ExplainRefusal, ReadOnlyRefusal, ScriptCheck, SqlDiagnostic, SqlProblem,
    TableColumns, Utf16Span,
};
use crate::sql_files::SqlFileError;
use crate::tunnel::TunnelError;
use crate::updates::{AvailableUpdate, DownloadProgress, UpdateError, UpdatePreferences};

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/app/core/ipc/testing/fixtures")
}

/// Writes `samples` to `<name>.json` when missing (or asked to), otherwise asserts the file matches.
pub(crate) fn check_fixture<T: Serialize>(name: &str, samples: &[T]) -> Value {
    let path = fixtures_dir().join(format!("{name}.json"));
    let actual = serde_json::to_value(samples).expect("fixture samples serialize");
    let update = std::env::var_os("OXBOW_UPDATE_FIXTURES").is_some();
    if update || !path.exists() {
        std::fs::create_dir_all(fixtures_dir()).expect("fixtures dir is writable");
        let mut text =
            serde_json::to_string_pretty(&sorted(actual.clone())).expect("JSON values serialize");
        text.push('\n');
        std::fs::write(&path, text).expect("fixture file is writable");
        return actual;
    }
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).expect("fixture is readable"))
        .expect("fixture is valid JSON");
    assert_eq!(
        saved,
        actual,
        "{} no longer matches the Rust wire format; regenerate it with OXBOW_UPDATE_FIXTURES=1 and \
         update the TypeScript types",
        path.display()
    );
    actual
}

/// `value` with every object's keys in alphabetical order, so the files do not depend on field order (`serde_json`
/// keeps insertion order here, for the Claude Desktop config).
fn sorted(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> = map
                .into_iter()
                .map(|(key, value)| (key, sorted(value)))
                .collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(entries.into_iter().collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

/// For types the frontend sends: the fixture must also deserialize back to the same JSON.
fn check_input_fixture<T: Serialize + DeserializeOwned>(name: &str, samples: &[T]) {
    let json = check_fixture(name, samples);
    let parsed: Vec<T> = serde_json::from_value(json.clone()).expect("fixture deserializes");
    assert_eq!(serde_json::to_value(parsed).unwrap(), json);
}

fn column(name: &str, type_name: &str, nullable: Option<bool>, key: bool) -> ColumnMeta {
    ColumnMeta {
        name: name.into(),
        type_name: type_name.into(),
        nullable,
        is_primary_key: key,
        source: None,
    }
}

fn cells() -> Vec<Cell> {
    vec![
        Cell::Null,
        Cell::Bool(true),
        Cell::Int(42),
        Cell::Int(-9_007_199_254_740_991),
        Cell::Int(9_007_199_254_740_992),
        Cell::Int(i64::MIN),
        Cell::Float(1.5),
        Cell::Float(-0.0),
        Cell::Float(f64::NAN),
        Cell::Float(f64::INFINITY),
        Cell::Float(f64::NEG_INFINITY),
        Cell::Decimal("12345678901234567890.0001".into()),
        Cell::Text("ñandú 🦀".into()),
        Cell::Bytes(vec![0x00, 0xab, 0xff]),
        Cell::Json(r#"{"b":1,"a":12345678901234567890123}"#.into()),
        Cell::Uuid("6f1c1a4e-5b8e-4f0a-9c3d-2a1b0c9d8e7f".into()),
        Cell::Date("2026-10-21".into()),
        Cell::Time("23:59:59.999999+05:30".into()),
        Cell::Timestamp("2026-10-21T01:56:09.123456".into()),
        Cell::TimestampTz("2026-10-21T01:56:09-03:00".into()),
        Cell::Array(vec![Cell::Int(1), Cell::Null, Cell::Array(Vec::new())]),
        Cell::Other {
            type_name: "tsvector".into(),
            text: "'a':1".into(),
        },
    ]
}

#[test]
fn cell_matches_its_fixture() {
    let samples = cells();
    let json = check_fixture("cell", &samples);
    // NaN != NaN, so the round trip is compared as JSON.
    let parsed: Vec<Cell> = serde_json::from_value(json.clone()).expect("fixture deserializes");
    assert_eq!(serde_json::to_value(parsed).unwrap(), json);
}

#[test]
fn connection_import_scan_matches_its_fixture() {
    use crate::connections::import::{
        FoundConnection, ImportSource, PasswordState, ScanReport, SourceNote, SourceReport,
    };
    let mut dbeaver = SourceReport::present(ImportSource::DBeaver);
    dbeaver.note(SourceNote::PasswordsUnreadable);
    dbeaver.note(SourceNote::UnsupportedEngines { count: 2 });
    let mut tableplus = SourceReport::present(ImportSource::TablePlus);
    tableplus.note(SourceNote::Unreadable {
        file: "Connections.plist".into(),
    });
    let mut found = FoundConnection::new(
        ImportSource::DBeaver,
        "dbeaver:General:postgres-jdbc-1".into(),
        "Production".into(),
        EngineKind::Postgres,
    );
    found.config.host = "db.example.com".into();
    found.config.user = "app".into();
    found.config.read_only = true;
    found.password = PasswordState::Unreadable;
    found.duplicate_of = Some("Prod".into());
    let pgpass = FoundConnection::new(
        ImportSource::PgPass,
        "pgpass:0".into(),
        "shop on db".into(),
        EngineKind::Postgres,
    )
    .with_password(Some("never sent".into()));
    check_fixture(
        "connection-import-scan",
        &[ScanReport {
            sources: vec![
                tableplus,
                dbeaver,
                SourceReport::absent(ImportSource::DataGrip),
                SourceReport::present(ImportSource::PgPass),
                SourceReport::absent(ImportSource::MyCnf),
            ],
            connections: vec![found, pgpass],
        }],
    );
}

#[test]
fn import_outcome_matches_its_fixture() {
    check_fixture(
        "import-outcome",
        &[crate::connections::import::ImportOutcome {
            imported: 4,
            without_password: 1,
        }],
    );
}

#[test]
fn engine_kind_matches_its_fixture() {
    check_input_fixture(
        "engine-kind",
        &[EngineKind::Postgres, EngineKind::MySql, EngineKind::MariaDb],
    );
}

#[test]
fn tls_mode_matches_its_fixture() {
    check_input_fixture(
        "tls-mode",
        &[
            TlsMode::Disable,
            TlsMode::Prefer,
            TlsMode::Require,
            TlsMode::VerifyCa,
            TlsMode::VerifyFull,
        ],
    );
}

#[test]
fn connection_config_matches_its_fixture() {
    check_input_fixture(
        "connection-config",
        &[
            ConnectionConfig {
                id: "c1".into(),
                name: "Local Postgres".into(),
                engine: EngineKind::Postgres,
                host: "localhost".into(),
                port: 54329,
                user: "oxbow".into(),
                database: Some("oxbow".into()),
                tls: TlsMode::VerifyFull,
                ca_file: Some("/Users/me/ca.crt".into()),
                client_certificate: Some(ClientCertificate {
                    cert_file: "/Users/me/client.crt".into(),
                    key_file: "/Users/me/client.key".into(),
                }),
                secret_ref: Some("connection:c1".into()),
                ssh: None,
                query_timeout_seconds: Some(30),
                read_only: false,
            },
            ConnectionConfig {
                id: "c2".into(),
                name: "Local MySQL".into(),
                engine: EngineKind::MySql,
                host: "127.0.0.1".into(),
                port: 33069,
                user: "root".into(),
                database: None,
                tls: TlsMode::Disable,
                ca_file: None,
                client_certificate: None,
                secret_ref: None,
                ssh: None,
                query_timeout_seconds: None,
                read_only: true,
            },
            ConnectionConfig {
                id: "c3".into(),
                name: "Production through the bastion".into(),
                engine: EngineKind::Postgres,
                host: "db.internal".into(),
                port: 5432,
                user: "app".into(),
                database: Some("app".into()),
                tls: TlsMode::VerifyFull,
                ca_file: None,
                client_certificate: None,
                secret_ref: Some("connection:c3".into()),
                ssh: Some(SshTunnelConfig {
                    host: "bastion.example.com".into(),
                    port: 22,
                    user: "deploy".into(),
                    auth: SshAuth::Password,
                    secret_ref: Some("ssh-tunnel:c3".into()),
                }),
                query_timeout_seconds: None,
                read_only: false,
            },
            ConnectionConfig {
                id: "c4".into(),
                name: "Staging with a key".into(),
                engine: EngineKind::MySql,
                host: "localhost".into(),
                port: 3306,
                user: "app".into(),
                database: None,
                tls: TlsMode::Prefer,
                ca_file: None,
                client_certificate: None,
                secret_ref: None,
                ssh: Some(SshTunnelConfig {
                    host: "10.0.0.5".into(),
                    port: 2222,
                    user: "deploy".into(),
                    auth: SshAuth::PrivateKey {
                        key_file: "/Users/me/.ssh/id_ed25519".into(),
                    },
                    secret_ref: None,
                }),
                query_timeout_seconds: None,
                read_only: false,
            },
            ConnectionConfig {
                id: "c5".into(),
                name: "Through ssh-agent".into(),
                engine: EngineKind::Postgres,
                host: "localhost".into(),
                port: 5432,
                user: "app".into(),
                database: None,
                tls: TlsMode::Disable,
                ca_file: None,
                client_certificate: None,
                secret_ref: None,
                ssh: Some(SshTunnelConfig {
                    host: "bastion".into(),
                    port: 22,
                    user: "deploy".into(),
                    auth: SshAuth::Agent,
                    secret_ref: None,
                }),
                query_timeout_seconds: None,
                read_only: false,
            },
        ],
    );
}

#[test]
fn column_meta_matches_its_fixture() {
    check_fixture(
        "column-meta",
        &[
            column("id", "int8", Some(false), true),
            column("name", "text", Some(true), false),
            column("total", "numeric", None, false),
        ],
    );
}

#[test]
fn query_summary_matches_its_fixture() {
    check_fixture(
        "query-summary",
        &[
            QuerySummary {
                rows_returned: 500,
                rows_affected: None,
                elapsed_ms: 12,
                time_zone: Some("America/Argentina/Buenos_Aires".into()),
                stopped_early: false,
                messages: vec![
                    ServerMessage {
                        severity: "NOTICE".into(),
                        message: "hi 1".into(),
                        detail: None,
                        hint: None,
                        code: Some("00000".into()),
                    },
                    ServerMessage {
                        severity: "WARNING".into(),
                        message: "careful".into(),
                        detail: Some("some detail".into()),
                        hint: Some("some hint".into()),
                        code: Some("01000".into()),
                    },
                ],
            },
            QuerySummary {
                rows_returned: 0,
                rows_affected: Some(3),
                elapsed_ms: 1,
                time_zone: None,
                stopped_early: true,
                messages: Vec::new(),
            },
        ],
    );
}

#[test]
fn query_event_matches_its_fixture() {
    check_fixture(
        "query-event",
        &[
            QueryEvent::Columns {
                columns: vec![
                    column("id", "int8", None, false),
                    column("name", "text", None, false),
                ],
            },
            QueryEvent::Rows {
                rows: vec![
                    vec![Cell::Int(1), Cell::Text("first".into())],
                    vec![Cell::Int(2), Cell::Null],
                ],
            },
            QueryEvent::Progress {
                buffered_rows: 1500,
            },
        ],
    );
}

fn summary(rows_returned: u64, stopped_early: bool) -> QuerySummary {
    QuerySummary {
        rows_returned,
        rows_affected: None,
        elapsed_ms: 7,
        time_zone: None,
        stopped_early,
        messages: Vec::new(),
    }
}

#[test]
fn run_result_matches_its_fixture() {
    check_fixture(
        "run-result",
        &[
            RunResult {
                summary: summary(3, false),
                result_id: "result-1".into(),
                rows_buffered: 3,
                truncated: false,
                can_fetch_more: false,
                at_memory_limit: false,
                page_size: 100,
                changes_schema: false,
                edit_target: Some(EditTarget {
                    schema: "public".into(),
                    table: "people".into(),
                    columns: vec!["id".into(), "name".into()],
                    key_columns: vec!["id".into()],
                }),
                column_sources: vec![
                    Some(ColumnSource {
                        schema: "public".into(),
                        table: "people".into(),
                        column: "id".into(),
                    }),
                    None,
                ],
            },
            RunResult {
                summary: summary(10_000, true),
                result_id: "result-2".into(),
                rows_buffered: 10_000,
                truncated: true,
                can_fetch_more: true,
                at_memory_limit: true,
                page_size: 250,
                changes_schema: true,
                edit_target: None,
                column_sources: Vec::new(),
            },
        ],
    );
}

#[test]
fn key_row_matches_its_fixture() {
    check_fixture(
        "key-row",
        &[
            KeyRow {
                columns: vec![
                    column("id", "int4", Some(false), true),
                    column("name", "text", Some(true), false),
                ],
                values: Some(vec![Cell::Int(7), Cell::Text("Ada".into())]),
                ambiguous: false,
            },
            KeyRow {
                columns: vec![column("id", "int4", Some(false), true)],
                values: None,
                ambiguous: false,
            },
        ],
    );
}

#[test]
fn fetch_more_result_matches_its_fixture() {
    check_fixture(
        "fetch-more-result",
        &[
            FetchMoreResult {
                rows_buffered: 20_000,
                truncated: true,
                can_fetch_more: true,
                at_memory_limit: true,
            },
            FetchMoreResult {
                rows_buffered: 23_456,
                truncated: false,
                can_fetch_more: false,
                at_memory_limit: false,
            },
        ],
    );
}

#[test]
fn fetched_page_matches_its_fixture() {
    check_fixture(
        "fetched-page",
        &[
            FetchedPage {
                rows: vec![vec![Cell::Int(1), Cell::Text("first".into())]],
                offset: 0,
                page_size: 100,
                has_more: true,
            },
            FetchedPage {
                rows: Vec::new(),
                offset: 5_000,
                page_size: 25,
                has_more: false,
            },
        ],
    );
}

#[test]
fn browse_result_matches_its_fixture() {
    check_fixture(
        "browse-result",
        &[
            BrowseResult {
                summary: summary(100, true),
                has_more: true,
                offset: 200,
                page_size: 100,
                stable_order: true,
                key_columns: vec!["id".into()],
                editable: true,
                first_key: Some(vec![Cell::Int(201)]),
                last_key: Some(vec![Cell::Int(300)]),
            },
            BrowseResult {
                summary: summary(12, false),
                has_more: false,
                offset: 0,
                page_size: 50,
                stable_order: false,
                key_columns: Vec::new(),
                editable: false,
                first_key: None,
                last_key: None,
            },
        ],
    );
}

#[test]
fn table_row_count_matches_its_fixture() {
    check_fixture("table-row-count", &[TableRowCount { rows: 12_345 }]);
}

#[test]
fn schema_objects_match_their_fixture() {
    check_fixture(
        "schema-objects",
        &[
            SchemaObjects {
                routines: vec![
                    RoutineInfo {
                        name: "add".into(),
                        kind: RoutineKind::Function,
                        arguments: "a integer, b integer DEFAULT 1".into(),
                        signature: "integer, integer".into(),
                        return_type: Some("integer".into()),
                        language: "sql".into(),
                    },
                    RoutineInfo {
                        name: "purge".into(),
                        kind: RoutineKind::Procedure,
                        arguments: String::new(),
                        signature: String::new(),
                        return_type: None,
                        language: "plpgsql".into(),
                    },
                ],
                sequences: vec![
                    SequenceInfo {
                        name: "orders_id_seq".into(),
                        data_type: "bigint".into(),
                        increment: "1".into(),
                        last_value: Some("42".into()),
                        owned_by: Some("orders.id".into()),
                    },
                    SequenceInfo {
                        name: "spare_seq".into(),
                        data_type: "integer".into(),
                        increment: "5".into(),
                        last_value: None,
                        owned_by: None,
                    },
                ],
                enums: vec![EnumTypeInfo {
                    name: "mood".into(),
                    labels: vec!["sad".into(), "ok".into(), "happy".into()],
                }],
                events: vec![EventInfo {
                    name: "nightly_cleanup".into(),
                    schedule: "EVERY 1 DAY".into(),
                    enabled: true,
                }],
            },
            SchemaObjects::default(),
        ],
    );
}

#[test]
fn schema_tree_matches_its_fixture() {
    let table = |name: &str, kind| TableNode {
        name: name.into(),
        kind,
    };
    check_fixture(
        "schema-tree",
        &[SchemaTree {
            schemas: vec![
                SchemaNode {
                    name: "public".into(),
                    tables: vec![
                        table("items", TableKind::Table),
                        table("item_names", TableKind::View),
                        table("item_totals", TableKind::MaterializedView),
                    ],
                },
                SchemaNode {
                    name: "empty".into(),
                    tables: Vec::new(),
                },
            ],
        }],
    );
}

fn structure_column(name: &str, data_type: &str, nullable: bool) -> StructureColumn {
    StructureColumn {
        name: name.into(),
        data_type: data_type.into(),
        nullable,
        default: None,
        comment: None,
        identity: None,
        generated: None,
        on_update: None,
        collation: None,
        is_primary_key: false,
    }
}

fn foreign_key(
    name: &str,
    (table, columns): (&str, &[&str]),
    (referenced_table, referenced_columns): (&str, &[&str]),
    on_update: ReferentialAction,
    on_delete: ReferentialAction,
) -> ForeignKey {
    let names = |columns: &[&str]| columns.iter().map(|&column| column.to_owned()).collect();
    ForeignKey {
        name: name.into(),
        schema: "public".into(),
        table: table.into(),
        columns: names(columns),
        referenced_schema: "public".into(),
        referenced_table: referenced_table.into(),
        referenced_columns: names(referenced_columns),
        on_update,
        on_delete,
    }
}

fn orders_structure() -> TableStructure {
    let id = StructureColumn {
        identity: Some(ColumnIdentity::ByDefault),
        is_primary_key: true,
        ..structure_column("id", "bigint", false)
    };
    let tenant = StructureColumn {
        is_primary_key: true,
        ..structure_column("tenant_id", "integer", false)
    };
    let code = StructureColumn {
        default: Some("'new'::character varying".into()),
        collation: Some("C".into()),
        ..structure_column("code", "character varying(40)", false)
    };
    let price = StructureColumn {
        comment: Some("Unit price".into()),
        ..structure_column("price", "numeric(10,2)", false)
    };
    let total = StructureColumn {
        generated: Some(GeneratedColumn {
            expression: "price * 2::numeric".into(),
            stored: true,
        }),
        ..structure_column("total", "numeric(12,2)", true)
    };
    let updated = StructureColumn {
        default: Some("CURRENT_TIMESTAMP(3)".into()),
        on_update: Some("CURRENT_TIMESTAMP(3)".into()),
        ..structure_column("updated_at", "timestamp(3)", true)
    };
    let index = |name: &str, columns: &[&str], unique, primary, method: &str| TableIndex {
        name: name.into(),
        columns: columns.iter().map(|&column| column.to_owned()).collect(),
        unique,
        primary,
        method: method.into(),
        predicate: None,
    };
    TableStructure {
        schema: "public".into(),
        name: "orders".into(),
        kind: TableKind::Table,
        comment: Some("Customer orders".into()),
        columns: vec![tenant, id, code, price, total, updated],
        primary_key: Some(PrimaryKey {
            name: "orders_pkey".into(),
            columns: vec!["tenant_id".into(), "id".into()],
        }),
        indexes: vec![
            index(
                "orders_code_key",
                &["tenant_id", "code"],
                true,
                false,
                "btree",
            ),
            TableIndex {
                predicate: Some("status = 'open'::text".into()),
                ..index(
                    "orders_open_idx",
                    &["created_at DESC"],
                    false,
                    false,
                    "btree",
                )
            },
            index("orders_pkey", &["tenant_id", "id"], true, true, "btree"),
        ],
        foreign_keys: vec![foreign_key(
            "orders_tenant_id_fkey",
            ("orders", &["tenant_id"]),
            ("tenants", &["id"]),
            ReferentialAction::Cascade,
            ReferentialAction::Restrict,
        )],
        referenced_by: vec![foreign_key(
            "order_lines_order_fkey",
            ("order_lines", &["tenant_id", "order_id"]),
            ("orders", &["tenant_id", "id"]),
            ReferentialAction::NoAction,
            ReferentialAction::SetNull,
        )],
        checks: vec![CheckConstraint {
            name: "orders_price_check".into(),
            expression: "price > 0::numeric".into(),
        }],
        uniques: vec![UniqueConstraint {
            name: "orders_code_key".into(),
            columns: vec!["tenant_id".into(), "code".into()],
        }],
        triggers: vec![TableTrigger {
            name: "orders_touch".into(),
            timing: TriggerTiming::Before,
            events: vec![TriggerEvent::Insert, TriggerEvent::Update],
            for_each_row: true,
            definition: "CREATE TRIGGER orders_touch BEFORE INSERT OR UPDATE ON public.orders \
                         FOR EACH ROW EXECUTE FUNCTION public.touch()"
                .into(),
        }],
        view_definition: None,
        ddl: "CREATE TABLE public.orders (\n    tenant_id integer NOT NULL\n);".into(),
    }
}

fn open_orders_view() -> TableStructure {
    TableStructure {
        schema: "public".into(),
        name: "open_orders".into(),
        kind: TableKind::View,
        comment: None,
        columns: vec![structure_column("id", "bigint", true)],
        primary_key: None,
        indexes: Vec::new(),
        foreign_keys: Vec::new(),
        referenced_by: Vec::new(),
        checks: Vec::new(),
        uniques: Vec::new(),
        triggers: vec![TableTrigger {
            name: "open_orders_insert".into(),
            timing: TriggerTiming::InsteadOf,
            events: vec![TriggerEvent::Insert],
            for_each_row: true,
            definition: "CREATE TRIGGER open_orders_insert INSTEAD OF INSERT ON public.open_orders \
                         FOR EACH ROW EXECUTE FUNCTION public.insert_order()"
                .into(),
        }],
        view_definition: Some(" SELECT id\n   FROM orders\n  WHERE status = 'open'::text;".into()),
        ddl: "CREATE VIEW public.open_orders AS\nSELECT id\n   FROM orders\n  WHERE status = 'open'::text;"
            .into(),
    }
}

#[test]
fn table_structure_matches_its_fixture() {
    let mut mysql = orders_structure();
    mysql.columns[1].identity = Some(ColumnIdentity::AutoIncrement);
    mysql.columns[4].generated = Some(GeneratedColumn {
        expression: "(`price` * 2)".into(),
        stored: false,
    });
    mysql.triggers[0].timing = TriggerTiming::After;
    mysql.triggers[0].events = vec![TriggerEvent::Delete];
    mysql.foreign_keys[0].on_delete = ReferentialAction::SetDefault;
    mysql.triggers.push(TableTrigger {
        name: "orders_audit".into(),
        timing: TriggerTiming::After,
        events: vec![TriggerEvent::Truncate],
        for_each_row: false,
        definition: "CREATE TRIGGER orders_audit AFTER TRUNCATE ON public.orders \
                     FOR EACH STATEMENT EXECUTE FUNCTION public.audit()"
            .into(),
    });
    let mut materialized = open_orders_view();
    materialized.kind = TableKind::MaterializedView;
    check_fixture(
        "table-structure",
        &[orders_structure(), mysql, open_orders_view(), materialized],
    );
}

#[test]
fn schema_diagram_matches_its_fixture() {
    let table = |structure: TableStructure| DiagramTable {
        name: structure.name,
        kind: structure.kind,
        comment: structure.comment,
        columns: structure.columns,
        primary_key: structure.primary_key,
        indexes: structure.indexes,
    };
    let orders = orders_structure();
    let foreign_keys = orders.foreign_keys.clone();
    check_fixture(
        "schema-diagram",
        &[
            SchemaDiagram {
                schema: "public".into(),
                tables: vec![table(open_orders_view()), table(orders)],
                foreign_keys,
            },
            SchemaDiagram {
                schema: "empty".into(),
                tables: Vec::new(),
                foreign_keys: Vec::new(),
            },
        ],
    );
}

#[test]
fn table_ref_matches_its_fixture() {
    check_input_fixture(
        "table-ref",
        &[
            TableRef {
                schema: Some("public".into()),
                table: "items".into(),
            },
            TableRef {
                schema: None,
                table: "items".into(),
            },
        ],
    );
}

#[test]
fn history_entry_matches_its_fixture() {
    check_fixture(
        "history-entry",
        &[
            HistoryEntry {
                sql: "select * from orders".into(),
                connection_id: "c1".into(),
                executed_at_ms: 1_792_000_000_000,
                duration_ms: 12,
                rows: Some(42),
                error: None,
            },
            HistoryEntry {
                sql: "select * from missing".into(),
                connection_id: "c1".into(),
                executed_at_ms: 1_792_000_001_000,
                duration_ms: 3,
                rows: None,
                error: Some("relation \"missing\" does not exist".into()),
            },
        ],
    );
}

#[test]
fn pending_change_matches_its_fixture() {
    check_input_fixture(
        "pending-change",
        &[
            PendingChange::Update {
                key: vec![("id".into(), Cell::Int(1))],
                set: vec![
                    ("name".into(), Cell::Text("renamed".into())),
                    ("deleted_at".into(), Cell::Null),
                ],
                defaults: vec!["updated_at".into()],
            },
            PendingChange::Insert {
                values: vec![("name".into(), Cell::Text("new".into()))],
            },
            PendingChange::Delete {
                key: vec![
                    ("tenant".into(), Cell::Int(7)),
                    ("id".into(), Cell::Int(9_007_199_254_740_993)),
                ],
            },
        ],
    );
}

#[test]
fn apply_edits_result_matches_its_fixture() {
    check_fixture(
        "apply-edits-result",
        &[ApplyEditsResult { rows_affected: 3 }],
    );
}

fn column_def(name: &str, data_type: &str, nullable: bool) -> ColumnDef {
    ColumnDef {
        name: name.into(),
        data_type: data_type.into(),
        nullable,
        default: None,
        auto_increment: false,
        on_update: None,
        comment: None,
        collation: None,
    }
}

#[test]
fn schema_change_matches_its_fixture() {
    let email = ColumnDef {
        collation: Some("C".into()),
        ..column_def("email", "varchar(120)", true)
    };
    check_input_fixture(
        "schema-change",
        &[
            SchemaChange::CreateTable {
                table: "people".into(),
                columns: vec![
                    ColumnDef {
                        auto_increment: true,
                        comment: Some("the key".into()),
                        ..column_def("id", "bigint", false)
                    },
                    ColumnDef {
                        default: Some("now()".into()),
                        on_update: Some("CURRENT_TIMESTAMP".into()),
                        ..column_def("updated_at", "timestamp", false)
                    },
                ],
                primary_key: vec!["id".into()],
            },
            SchemaChange::RenameTable {
                table: "people".into(),
                new_name: "persons".into(),
            },
            SchemaChange::DropTable {
                table: "old".into(),
            },
            SchemaChange::SetTableComment {
                table: "people".into(),
                comment: Some("Everyone we know".into()),
            },
            SchemaChange::AddColumn {
                table: "people".into(),
                column: email.clone(),
            },
            SchemaChange::RenameColumn {
                table: "people".into(),
                column: "email".into(),
                new_name: "mail".into(),
            },
            SchemaChange::DropColumn {
                table: "people".into(),
                column: "mail".into(),
            },
            SchemaChange::AlterColumn {
                table: "people".into(),
                before: email.clone(),
                after: ColumnDef {
                    nullable: false,
                    ..email
                },
            },
            SchemaChange::AddForeignKey {
                table: "orders".into(),
                name: None,
                columns: vec!["person_id".into()],
                referenced_table: "people".into(),
                referenced_columns: vec!["id".into()],
                on_update: ReferentialAction::NoAction,
                on_delete: ReferentialAction::Cascade,
            },
            SchemaChange::DropForeignKey {
                table: "orders".into(),
                name: "orders_person_id_fkey".into(),
            },
            SchemaChange::CreateIndex {
                table: "people".into(),
                name: Some("people_email_key".into()),
                columns: vec!["email".into()],
                unique: true,
            },
            SchemaChange::DropIndex {
                table: "people".into(),
                name: "people_email_key".into(),
            },
        ],
    );
}

#[test]
fn ddl_statement_matches_its_fixture() {
    check_fixture(
        "ddl-statement",
        &[DdlStatement {
            change: 1,
            last_change: 1,
            sql: r#"ALTER TABLE "public"."people" ADD COLUMN "email" varchar(120)"#.into(),
        }],
    );
}

#[test]
fn utf16_span_matches_its_fixture() {
    check_fixture("utf16-span", &[Utf16Span { start: 0, end: 8 }]);
}

#[test]
fn sql_catalog_matches_its_fixture() {
    check_input_fixture(
        "sql-catalog",
        &[Catalog {
            schemas: [("public".to_owned(), vec!["orders".to_owned()])].into(),
            columns: vec![TableColumns {
                schema: "public".into(),
                table: "orders".into(),
                columns: vec!["id".into(), "total".into()],
            }],
        }],
    );
}

#[test]
fn script_check_matches_its_fixture() {
    let span = Utf16Span { start: 7, end: 12 };
    let problems = [
        SqlProblem::UnterminatedString,
        SqlProblem::UnterminatedQuotedName,
        SqlProblem::UnterminatedComment,
        SqlProblem::UnclosedParenthesis,
        SqlProblem::UnopenedParenthesis,
        SqlProblem::UnknownStatement {
            word: "SELEC".into(),
        },
        SqlProblem::UnknownSchema {
            schema: "sale".into(),
        },
        SqlProblem::UnknownTable {
            schema: Some("sales".into()),
            table: "invoice".into(),
        },
        SqlProblem::UnknownTable {
            schema: None,
            table: "ordrs".into(),
        },
        SqlProblem::UnknownColumn {
            column: "totl".into(),
            tables: vec!["o".into(), "c".into()],
        },
        SqlProblem::UnknownQualifier { name: "x".into() },
    ];
    check_fixture(
        "script-check",
        &[ScriptCheck {
            diagnostics: problems
                .into_iter()
                .map(|problem| SqlDiagnostic { span, problem })
                .collect(),
            columns_needed: vec![CatalogTable {
                schema: "public".into(),
                table: "customers".into(),
            }],
        }],
    );
}

#[test]
fn export_format_matches_its_fixture() {
    check_input_fixture(
        "export-format",
        &[
            ExportFormat::Csv,
            ExportFormat::Tsv,
            ExportFormat::Json,
            ExportFormat::JsonLines,
            ExportFormat::Sql,
            ExportFormat::Markdown,
            ExportFormat::Html,
            ExportFormat::Xml,
            ExportFormat::Xlsx,
        ],
    );
}

#[test]
fn export_options_matches_its_fixture() {
    check_input_fixture(
        "export-options",
        &[
            ExportOptions::default(),
            ExportOptions {
                delimiter: CsvDelimiter::Semicolon,
                include_header: false,
                null_as_text: true,
                decimals_as_numbers: true,
                byte_order_mark: true,
                table: TableRef {
                    schema: Some("public".into()),
                    table: "items".into(),
                },
            },
        ],
    );
}

#[test]
fn export_source_matches_its_fixture() {
    check_input_fixture(
        "export-source",
        &[
            ExportSource::Result {
                result_id: "result-1".into(),
                scope: ResultScope::Page {
                    offset: 100,
                    size: 100,
                },
                columns: None,
            },
            ExportSource::Result {
                result_id: "result-1".into(),
                scope: ResultScope::All,
                columns: None,
            },
            ExportSource::Result {
                result_id: "result-1".into(),
                scope: ResultScope::Rows {
                    indices: vec![4, 2],
                },
                columns: Some(vec![0, 3]),
            },
            ExportSource::Rows {
                session_id: "session-1".into(),
                columns: vec![column("id", "int8", Some(false), true)],
                rows: vec![vec![Cell::Int(1)], vec![Cell::Null]],
            },
            ExportSource::Query {
                session_id: "session-1".into(),
                sql: "select * from items".into(),
            },
            ExportSource::Table {
                session_id: "session-1".into(),
                schema: "public".into(),
                table: "items".into(),
                view: TableView::default(),
            },
            ExportSource::Table {
                session_id: "session-1".into(),
                schema: "public".into(),
                table: "items".into(),
                view: TableView {
                    sort: vec![
                        SortKey {
                            column: "total".into(),
                            direction: SortDirection::Desc,
                        },
                        SortKey {
                            column: "name".into(),
                            direction: SortDirection::Asc,
                        },
                    ],
                    filter: Some("total > 20".into()),
                },
            },
        ],
    );
}

#[test]
fn export_event_matches_its_fixture() {
    check_fixture(
        "export-event",
        &[ExportEvent::Progress {
            rows_written: 25_000,
        }],
    );
}

#[test]
fn export_file_result_matches_its_fixture() {
    check_fixture(
        "export-file-result",
        &[ExportFileResult {
            rows_written: 1_234_567,
        }],
    );
}

#[test]
fn command_error_matches_its_fixture() {
    let query = || DriverError::Query {
        message: "relation \"nope\" does not exist".into(),
        code: Some("42P01".into()),
    };
    let errors: Vec<CommandError> = vec![
        DriverError::UnsupportedEngine {
            engine: EngineKind::MySql,
        }
        .into(),
        DriverError::Unreachable {
            message: "connection refused".into(),
            reason: UnreachableReason::Refused,
        }
        .into(),
        DriverError::AuthenticationFailed {
            message: "password authentication failed".into(),
        }
        .into(),
        DriverError::AccessDenied {
            message: "no pg_hba.conf entry for host".into(),
        }
        .into(),
        DriverError::UnsupportedAuthentication {
            message: "unknown authentication plugin".into(),
        }
        .into(),
        DriverError::DatabaseNotFound {
            message: "database \"shop\" does not exist".into(),
        }
        .into(),
        DriverError::Tls {
            message: "certificate is not trusted".into(),
        }
        .into(),
        DriverError::ClientCertificate {
            message: "the server rejected the client certificate".into(),
        }
        .into(),
        query().into(),
        DriverError::Query {
            message: "syntax error".into(),
            code: None,
        }
        .into(),
        DriverError::Cancelled.into(),
        DriverError::TimedOut { seconds: 30 }.into(),
        DriverError::ConnectionLost {
            message: "server closed the connection".into(),
        }
        .into(),
        DriverError::SinkClosed.into(),
        ConnectionServiceError::from(ConnectionStoreError::Corrupt).into(),
        ConnectionServiceError::from(ConnectionStoreError::UnsupportedVersion { version: 2 })
            .into(),
        ConnectionServiceError::from(ConnectionStoreError::from(std::io::Error::other("denied")))
            .into(),
        ConnectionServiceError::from(SecretError::Unavailable).into(),
        ConnectionServiceError::from(SecretError::Backend {
            operation: "read".into(),
        })
        .into(),
        HistoryError::from(std::io::Error::other("denied")).into(),
        CommandFailure::SessionNotFound {
            session_id: "session-1".into(),
        }
        .into(),
        CommandFailure::ResultNotFound {
            result_id: "result-1".into(),
        }
        .into(),
        CommandFailure::ConnectionNotFound {
            connection_id: "c1".into(),
        }
        .into(),
        CommandFailure::InvalidChange {
            index: 0,
            error: EditError::MissingKey,
        }
        .into(),
        CommandFailure::InvalidChange {
            index: 1,
            error: EditError::NullKey {
                column: "id".into(),
            },
        }
        .into(),
        CommandFailure::InvalidChange {
            index: 2,
            error: EditError::EmptySet,
        }
        .into(),
        CommandFailure::ChangeFailed {
            index: 4,
            error: query(),
        }
        .into(),
        CommandFailure::RowCountMismatch {
            index: 5,
            rows_affected: Some(0),
        }
        .into(),
        CommandFailure::RowCountMismatch {
            index: 6,
            rows_affected: None,
        }
        .into(),
        CommandFailure::TransactionFailed {
            error: DriverError::ConnectionLost {
                message: "server closed the connection".into(),
            },
        }
        .into(),
        CommandFailure::ConnectionReset {
            statement_may_have_run: true,
            transaction_lost: true,
            reconnected: true,
            message: "The connection was lost while the statement ran.".into(),
        }
        .into(),
        CommandFailure::McpSettings {
            message: "could not read or write the MCP settings file: denied".into(),
        }
        .into(),
        CommandFailure::ClaudeCodeNotFound {
            command: "claude mcp add --scope user oxbow -- /x/oxbow-mcp --socket /y/mcp.sock"
                .into(),
        }
        .into(),
        CommandFailure::ClaudeCodeFailed {
            message: "MCP server oxbow already exists".into(),
        }
        .into(),
        CommandFailure::DefaultAccountFolder {
            client: AccountClient::Codex,
        }
        .into(),
        CommandFailure::McpAppFailed {
            app: McpApp::Codex,
            message: "config.toml is not valid TOML".into(),
        }
        .into(),
        ExportError::WriteFailed {
            message: "No space left on device (os error 28)".into(),
        }
        .into(),
        ExportError::TooManyRows {
            format: ExportFormat::Xlsx,
            limit: 1_048_576,
        }
        .into(),
        ExportError::NotText {
            format: ExportFormat::Xlsx,
        }
        .into(),
        ExportError::NeedsLoadedRows.into(),
        ExportError::RowOutOfRange { index: 10_000 }.into(),
        ExportError::ColumnOutOfRange { index: 12 }.into(),
        ExportError::EmptyTableName.into(),
        SavedQueryError::SavedQueriesCorrupt.into(),
        SavedQueryError::SavedQueriesUnsupportedVersion { version: 2 }.into(),
        SavedQueryError::from(std::io::Error::other("denied")).into(),
        SavedQueryError::SavedQueryNotFound { id: "q1".into() }.into(),
        SavedQueryError::EmptyQueryName.into(),
        SavedQueryError::QueryFolderNotFound { id: "f1".into() }.into(),
        SavedQueryError::EmptyFolderName.into(),
        SqlFileError::SqlFileMissing.into(),
        SqlFileError::SqlFileNotText.into(),
        SqlFileError::SqlFileChanged.into(),
        SqlFileError::from(std::io::Error::other("denied")).into(),
        TunnelError::SshUnreachable {
            message: "Connection refused (os error 61)".into(),
        }
        .into(),
        TunnelError::SshAuthFailed {
            message: "the password for deploy was not accepted".into(),
        }
        .into(),
        TunnelError::SshKey {
            message: "/Users/me/.ssh/id_ed25519: the key is protected by a passphrase; enter it"
                .into(),
        }
        .into(),
        TunnelError::SshAgent {
            message: "no ssh-agent is running (SSH_AUTH_SOCK is not set)".into(),
        }
        .into(),
        TunnelError::SshUnknownHostKey {
            host: "bastion.example.com".into(),
            port: 22,
            algorithm: "ssh-ed25519".into(),
            fingerprint: "SHA256:2q5jjpxcRQyMmqfR6Pbd7Cl5ZrWyX4Xb1yLy8YyZq0E".into(),
            public_key:
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ"
                    .into(),
        }
        .into(),
        TunnelError::SshHostKeyMismatch {
            host: "bastion.example.com".into(),
            port: 22,
            algorithm: "ssh-ed25519".into(),
            fingerprint: "SHA256:2q5jjpxcRQyMmqfR6Pbd7Cl5ZrWyX4Xb1yLy8YyZq0E".into(),
        }
        .into(),
        TunnelError::SshForwardRefused {
            host: "db.internal".into(),
            port: 5432,
            message: "port forwarding is disabled on the SSH server (AllowTcpForwarding)".into(),
        }
        .into(),
        TunnelError::SshKnownHosts {
            message: "Permission denied (os error 13)".into(),
        }
        .into(),
        UpdateError::UpdateCheckFailed.into(),
        UpdateError::UpdateDownloadFailed.into(),
        UpdateError::UpdateNotSigned.into(),
        UpdateError::UpdateInstallFailed.into(),
        UpdateError::NoUpdatePending.into(),
        UpdateError::from(std::io::Error::other("denied")).into(),
        ImportError::FileUnreadable {
            message: "No such file or directory (os error 2)".into(),
        }
        .into(),
        ImportError::UnknownImportFormat.into(),
        ImportError::NotUtf8 { row: 12 }.into(),
        ImportError::MalformedRow {
            row: 3,
            message: "CSV parse error: record 3 (line: 4, byte: 52): found unclosed quote".into(),
        }
        .into(),
        ImportError::WrongValueCount {
            row: 7,
            expected: 4,
            found: 3,
        }
        .into(),
        ImportError::SpreadsheetUnreadable {
            message: "Xlsx error: Workbook is password protected".into(),
        }
        .into(),
        ImportError::SheetNotFound {
            sheet: "People".into(),
        }
        .into(),
        ImportError::CellError {
            row: 4,
            column: "total".into(),
            error: "#DIV/0!".into(),
        }
        .into(),
        ImportError::InvalidJson {
            message: "EOF while parsing a list at line 1 column 10".into(),
        }
        .into(),
        ImportError::NotAnObject { row: 2 }.into(),
        ImportError::NoFileColumns.into(),
        CommandFailure::UnknownSourceColumn {
            name: "email".into(),
        }
        .into(),
        CommandFailure::UnknownTargetColumn {
            name: "e_mail".into(),
        }
        .into(),
        CommandFailure::NothingToImport.into(),
        CommandFailure::InvalidNewTable {
            error: DdlError::InvalidType {
                column: "id".into(),
                reason: "it ends the statement".into(),
            },
        }
        .into(),
        CommandFailure::CreateTableFailed {
            error: DriverError::Query {
                message: "relation \"people\" already exists".into(),
                code: Some("42P07".into()),
            },
        }
        .into(),
        CommandFailure::ImportRowFailed {
            row: 1234,
            error: DriverError::Query {
                message: "invalid input syntax for type integer: \"abc\"".into(),
                code: Some("22P02".into()),
            },
        }
        .into(),
        CommandFailure::ImportStopped.into(),
        CommandFailure::ExplainRefused {
            reason: ExplainRefusal::NotOneStatement,
        }
        .into(),
        CommandFailure::ExplainRefused {
            reason: ExplainRefusal::AlreadyExplained,
        }
        .into(),
        CommandFailure::ExplainRefused {
            reason: ExplainRefusal::AnalyzeNeedsRead,
        }
        .into(),
        CommandFailure::ExplainRefused {
            reason: ExplainRefusal::AnalyzeUnsupported,
        }
        .into(),
        CommandFailure::InvalidSchemaChange {
            index: 2,
            error: DdlError::RenameInAlter {
                column: "email".into(),
            },
        }
        .into(),
        CommandFailure::SchemaChangeFailed {
            index: 3,
            last: 4,
            applied: 3,
            error: DriverError::Query {
                message: "Duplicate column name 'email'".into(),
                code: Some("1060".into()),
            },
        }
        .into(),
        CommandFailure::ReadOnlyConnection {
            reason: ReadOnlyRefusal::TurnsOffReadOnly,
        }
        .into(),
        CommandFailure::MissingParameter {
            name: "customer_id".into(),
        }
        .into(),
        CommandFailure::ReadOnlyConnection {
            reason: ReadOnlyRefusal::ChangesServer,
        }
        .into(),
        CommandFailure::AdminRefused {
            reason: AdminRefusal::CurrentDatabase,
        }
        .into(),
        CommandFailure::TransactionRefused {
            reason: TransactionRefusal::ImplicitCommit,
        }
        .into(),
        CommandFailure::TransactionRefused {
            reason: TransactionRefusal::TransactionOpen,
        }
        .into(),
        CommandFailure::TransactionRefused {
            reason: TransactionRefusal::TransactionFailed,
        }
        .into(),
        CommandFailure::DefinitionRefused {
            reason: DefinitionRefusal::OtherObject,
        }
        .into(),
        CommandFailure::DefinitionFailed {
            line: Some(4),
            outcome: DefinitionOutcome::Restored,
            error: query(),
        }
        .into(),
    ];
    check_fixture("command-error", &errors);
}

#[test]
fn transaction_event_matches_its_fixture() {
    let state = TransactionState {
        manual_commit: true,
        open: true,
        failed: false,
        statements: 3,
        schema_changes_commit: true,
    };
    check_fixture(
        "transaction-event",
        &[
            TransactionEvent {
                session_id: "session-1".into(),
                state: state.clone(),
            },
            TransactionEvent {
                session_id: "session-1".into(),
                state: TransactionState {
                    manual_commit: false,
                    open: false,
                    failed: false,
                    statements: 0,
                    schema_changes_commit: false,
                },
            },
            TransactionEvent {
                session_id: "session-2".into(),
                state: TransactionState {
                    failed: true,
                    ..state
                },
            },
        ],
    );
}

#[test]
fn query_plan_matches_its_fixture() {
    check_fixture("query-plan", &crate::plan::fixture_samples());
}

#[test]
fn import_options_match_their_fixture() {
    check_input_fixture(
        "import-options",
        &[
            ImportOptions::default(),
            ImportOptions {
                format: Some(ImportFormat::Excel),
                separator: Some(Separator::Semicolon),
                encoding: Some(TextEncoding::Windows1252),
                header_row: false,
                sheet: Some("People".into()),
                empty_as_null: false,
            },
            ImportOptions {
                format: Some(ImportFormat::Tsv),
                separator: Some(Separator::Tab),
                encoding: Some(TextEncoding::Utf16),
                ..ImportOptions::default()
            },
            ImportOptions {
                format: Some(ImportFormat::Json),
                separator: Some(Separator::Pipe),
                ..ImportOptions::default()
            },
            ImportOptions {
                format: Some(ImportFormat::Csv),
                separator: Some(Separator::Comma),
                encoding: Some(TextEncoding::Utf8),
                ..ImportOptions::default()
            },
        ],
    );
}

#[test]
fn import_target_matches_its_fixture() {
    check_input_fixture(
        "import-target",
        &[
            ImportTarget::ExistingTable {
                schema: "public".into(),
                table: "people".into(),
                columns: vec![ColumnMapping {
                    source: "Name".into(),
                    target: "name".into(),
                }],
            },
            ImportTarget::NewTable {
                schema: "app".into(),
                table: "people".into(),
                columns: vec![NewTableColumn {
                    source: "id".into(),
                    name: "id".into(),
                    data_type: "bigint".into(),
                }],
                primary_key: vec!["id".into()],
            },
        ],
    );
}

#[test]
fn import_preview_matches_its_fixture() {
    let column = |name: &str, kind, suggested_type: &str| PreviewColumn {
        name: name.into(),
        kind,
        suggested_type: suggested_type.into(),
    };
    check_fixture(
        "import-preview",
        &[
            ImportPreview {
                format: ImportFormat::Csv,
                separator: Some(Separator::Comma),
                encoding: Some(TextEncoding::Utf8),
                sheets: Vec::new(),
                sheet: None,
                columns: vec![
                    column("id", ValueKind::Integer, "integer"),
                    column("big", ValueKind::BigInteger, "bigint"),
                    column("price", ValueKind::Decimal, "numeric"),
                    column("ratio", ValueKind::Float, "double precision"),
                    column("active", ValueKind::Boolean, "boolean"),
                    column("born", ValueKind::Date, "date"),
                    column("opens", ValueKind::Time, "time"),
                    column("seen", ValueKind::Timestamp, "timestamp"),
                    column("paid", ValueKind::TimestampTz, "timestamptz"),
                    column("meta", ValueKind::Json, "jsonb"),
                    column("name", ValueKind::Text, "text"),
                ],
                type_choices: vec!["text".into(), "integer".into()],
                rows: vec![vec![
                    Cell::Text("1".into()),
                    Cell::Text("3000000000".into()),
                    Cell::Text("19.99".into()),
                    Cell::Text("1e-3".into()),
                    Cell::Text("true".into()),
                    Cell::Text("2026-10-21".into()),
                    Cell::Text("09:30".into()),
                    Cell::Text("2026-10-21 10:00:00".into()),
                    Cell::Text("2026-10-21T10:00:00Z".into()),
                    Cell::Null,
                    Cell::Text("Ada".into()),
                ]],
                sampled_rows: 1,
                more_rows: false,
            },
            ImportPreview {
                format: ImportFormat::Excel,
                separator: None,
                encoding: None,
                sheets: vec!["People".into(), "Orders".into()],
                sheet: Some("People".into()),
                columns: vec![column("id", ValueKind::Integer, "int")],
                type_choices: vec!["int".into(), "text".into()],
                rows: vec![vec![Cell::Int(1)]],
                sampled_rows: 1000,
                more_rows: true,
            },
        ],
    );
}

#[test]
fn import_summary_matches_its_fixture() {
    check_fixture(
        "import-summary",
        &[
            ImportSummary {
                rows_imported: 1_200,
                created_table: false,
            },
            ImportSummary {
                rows_imported: 3,
                created_table: true,
            },
        ],
    );
}

#[test]
fn import_event_matches_its_fixture() {
    check_fixture(
        "import-event",
        &[ImportEvent::Progress { rows_imported: 500 }],
    );
}

#[test]
fn available_update_matches_its_fixture() {
    check_fixture(
        "available-update",
        &[
            AvailableUpdate {
                version: "0.2.0".into(),
                current_version: "0.1.1".into(),
                notes: Some("Updates now install from inside Oxbow.".into()),
            },
            AvailableUpdate {
                version: "0.2.1".into(),
                current_version: "0.2.0".into(),
                notes: None,
            },
        ],
    );
}

#[test]
fn download_progress_matches_its_fixture() {
    check_fixture(
        "download-progress",
        &[
            DownloadProgress {
                downloaded: 524_288,
                total: Some(9_603_483),
            },
            DownloadProgress {
                downloaded: 1_024,
                total: None,
            },
        ],
    );
}

#[test]
fn update_preferences_match_their_fixture() {
    check_fixture(
        "update-preferences",
        &[
            UpdatePreferences {
                check_automatically: true,
            },
            UpdatePreferences {
                check_automatically: false,
            },
        ],
    );
}

#[test]
fn saved_query_matches_its_fixture() {
    check_fixture(
        "saved-query",
        &[SavedQuery {
            id: "q18f2a".into(),
            connection_id: "c1".into(),
            name: "Late shipments".into(),
            sql: "select * from shipments where late".into(),
            updated_at_ms: 1_761_120_000_000,
            folder_id: Some("f18f2b".into()),
        }],
    );
}

#[test]
fn query_folder_matches_its_fixture() {
    check_fixture(
        "query-folder",
        &[QueryFolder {
            id: "f18f2b".into(),
            name: "Reports".into(),
            collapsed: true,
        }],
    );
}

#[test]
fn diagram_layout_matches_its_fixture() {
    check_input_fixture(
        "diagram-layout",
        &[
            DiagramLayout {
                positions: [
                    ("orders".to_owned(), TablePosition { x: 40.0, y: -12.5 }),
                    ("users".to_owned(), TablePosition { x: 360.0, y: 0.0 }),
                ]
                .into(),
            },
            DiagramLayout::default(),
        ],
    );
}

#[test]
fn open_tabs_match_their_fixture() {
    check_input_fixture(
        "open-tabs",
        &[
            OpenTabs {
                tabs: vec![
                    OpenTab::Query {
                        query_id: "q18f2a".into(),
                    },
                    OpenTab::Table {
                        schema: Some("public".into()),
                        table: "orders".into(),
                        table_kind: TableKind::Table,
                    },
                    OpenTab::Table {
                        schema: None,
                        table: "users".into(),
                        table_kind: TableKind::MaterializedView,
                    },
                    OpenTab::Diagram {
                        schema: "public".into(),
                    },
                    OpenTab::File {
                        path: "reports/monthly.sql".into(),
                    },
                ],
                active: Some(1),
            },
            OpenTabs::default(),
        ],
    );
}

#[test]
fn mcp_status_matches_its_fixture() {
    check_fixture(
        "mcp-status",
        &[McpStatus {
            enabled: true,
            clients: vec!["claude-code".into()],
            connections: vec![
                McpConnectionRow {
                    id: "c1".into(),
                    name: "Bookshop".into(),
                    engine: EngineKind::Postgres,
                    local: true,
                    access: ConnectionAccess {
                        schema: true,
                        queries: QueryAccess::ReadOnly,
                        changes: ChangesAccess::Off,
                        editor: false,
                    },
                    mcp_user: None,
                    hidden: HiddenObjects::default(),
                    protected: false,
                },
                McpConnectionRow {
                    id: "c2".into(),
                    name: "Production".into(),
                    engine: EngineKind::MySql,
                    local: false,
                    access: ConnectionAccess::default(),
                    mcp_user: Some("oxbow_reader".into()),
                    hidden: HiddenObjects {
                        tables: vec![HiddenTable {
                            schema: "shop".into(),
                            table: "payments".into(),
                        }],
                        columns: vec![HiddenColumn {
                            schema: "shop".into(),
                            table: "customers".into(),
                            column: "email".into(),
                        }],
                    },
                    protected: true,
                },
            ],
            bridge_found: false,
            claude_code_command:
                "claude mcp add --scope user oxbow -- /x/oxbow-mcp --socket /y/mcp.sock".into(),
            claude_code: Registration::Registered,
            account_folders: vec![
                AccountFolderStatus {
                    client: AccountClient::ClaudeCode,
                    folder: "/home/me/.claude-work".into(),
                    command: Some(
                        "CLAUDE_CONFIG_DIR=/home/me/.claude-work command claude mcp add --scope user oxbow -- \
                              /x/oxbow-mcp --socket /y/mcp.sock"
                            .into(),
                    ),
                    registration: Registration::NotRegistered,
                },
                AccountFolderStatus {
                    client: AccountClient::Codex,
                    folder: "/home/me/.codex-work".into(),
                    command: None,
                    registration: Registration::Registered,
                },
            ],
            apps: vec![
                AppRegistration {
                    app: McpApp::ClaudeDesktop,
                    registration: Registration::OutOfDate,
                },
                AppRegistration {
                    app: McpApp::Codex,
                    registration: Registration::NotRegistered,
                },
            ],
        }],
    );
}

#[test]
fn mcp_connection_access_matches_its_fixture() {
    check_input_fixture(
        "mcp-connection-access",
        &[
            ConnectionAccess::default(),
            ConnectionAccess {
                schema: true,
                queries: QueryAccess::ReadOnly,
                changes: ChangesAccess::Off,
                editor: false,
            },
            ConnectionAccess {
                schema: true,
                queries: QueryAccess::ReadWrite,
                changes: ChangesAccess::Off,
                editor: false,
            },
            ConnectionAccess {
                schema: true,
                queries: QueryAccess::ReadOnly,
                changes: ChangesAccess::ReviewInOxbow,
                editor: false,
            },
            ConnectionAccess {
                schema: true,
                queries: QueryAccess::Off,
                changes: ChangesAccess::Off,
                editor: true,
            },
        ],
    );
}

#[test]
fn mcp_activity_entry_matches_its_fixture() {
    let entry = |result, rows, message: Option<&str>| ActivityEntry {
        at: "2026-10-23T18:00:00Z".into(),
        client: Some("claude-code".into()),
        tool: "run_query".into(),
        connection_id: Some("c1".into()),
        connection_name: Some("Bookshop".into()),
        sql: Some("SELECT 1".into()),
        result,
        rows,
        millis: 4,
        message: message.map(str::to_owned),
    };
    check_fixture(
        "mcp-activity-entry",
        &[
            entry(ActivityResult::Done, Some(1), None),
            entry(
                ActivityResult::Blocked,
                None,
                Some("Blocked: send exactly one statement."),
            ),
            entry(
                ActivityResult::Error,
                None,
                Some("relation \"x\" does not exist"),
            ),
            entry(
                ActivityResult::Review,
                Some(3),
                Some("Sent for review: 2 updates, 1 delete on public.books"),
            ),
        ],
    );
}

#[test]
fn mcp_query_draft_matches_its_fixture() {
    check_fixture(
        "mcp-query-draft",
        &[QueryDraft {
            id: "1729700000000-2".into(),
            client: Some("claude-code".into()),
            connection_id: "c1".into(),
            connection_name: "Bookshop".into(),
            database: Some("shop".into()),
            title: Some("Add books.isbn".into()),
            sql: "ALTER TABLE books ADD isbn text;\nSELECT count(*) FROM books;".into(),
            summary: ScriptSummary {
                reads: 1,
                writes: 0,
                schema_changes: 1,
                other: 0,
            },
        }],
    );
}

#[test]
fn mcp_change_proposal_matches_its_fixture() {
    check_fixture(
        "mcp-change-proposal",
        &[ChangeProposal {
            id: "1729700000000-1".into(),
            client: Some("claude-code".into()),
            connection_id: "c1".into(),
            connection_name: "Bookshop".into(),
            database: Some("shop".into()),
            table: TableRef {
                schema: Some("public".into()),
                table: "books".into(),
            },
            changes: vec![
                PendingChange::Update {
                    key: vec![("id".into(), Cell::Int(1))],
                    set: vec![("title".into(), Cell::Text("Dune".into()))],
                    defaults: Vec::new(),
                },
                PendingChange::Insert {
                    values: vec![("title".into(), Cell::Text("Emma".into()))],
                },
                PendingChange::Delete {
                    key: vec![("id".into(), Cell::Int(7))],
                },
            ],
            filter: Some("\"id\" IN (1, 7)".into()),
        }],
    );
}

#[test]
fn process_list_matches_its_fixture() {
    check_fixture(
        "process-list",
        &[ProcessList {
            processes: vec![
                ServerProcess {
                    id: 4182,
                    user: Some("app".into()),
                    database: Some("shop".into()),
                    client: Some("10.0.0.4:51234".into()),
                    application: Some("psql".into()),
                    state: Some("active".into()),
                    seconds: Some(12),
                    query: Some("SELECT pg_sleep(30)".into()),
                },
                ServerProcess {
                    id: 9,
                    user: None,
                    database: None,
                    client: None,
                    application: None,
                    state: None,
                    seconds: None,
                    query: None,
                },
            ],
            sees_all: false,
        }],
    );
}

#[test]
fn server_user_matches_its_fixture() {
    check_fixture(
        "server-user",
        &[
            ServerUser {
                name: "app".into(),
                host: None,
                can_login: Some(true),
                attributes: vec!["Create Databases".into()],
                member_of: vec!["readers".into()],
            },
            ServerUser {
                name: "report".into(),
                host: Some("%".into()),
                can_login: None,
                attributes: Vec::new(),
                member_of: Vec::new(),
            },
        ],
    );
}

fn grant_scopes() -> Vec<GrantScope> {
    vec![
        GrantScope::Global,
        GrantScope::Database {
            database: "shop".into(),
        },
        GrantScope::Schema {
            schema: "sales".into(),
        },
        GrantScope::Table {
            schema: "sales".into(),
            table: "orders".into(),
        },
        GrantScope::AllTables {
            schema: "sales".into(),
        },
        GrantScope::DefaultTables {
            schema: None,
            owner: "app".into(),
        },
    ]
}

#[test]
fn user_grant_matches_its_fixture() {
    let grants: Vec<UserGrant> = grant_scopes()
        .into_iter()
        .map(|scope| UserGrant {
            scope,
            privileges: vec!["SELECT".into(), "CREATE VIEW".into()],
        })
        .collect();
    check_fixture("user-grant", &grants);
}

#[test]
fn admin_options_match_their_fixture() {
    check_fixture(
        "admin-options",
        &[AdminOptions {
            encodings: vec!["UTF8".into(), "LATIN1".into()],
            database_owner: true,
            user_hosts: false,
            scopes: [
                ScopeKind::Global,
                ScopeKind::Database,
                ScopeKind::Schema,
                ScopeKind::Table,
                ScopeKind::AllTables,
                ScopeKind::DefaultTables,
            ]
            .into_iter()
            .map(|scope| ScopePrivileges {
                scope,
                privileges: vec!["SELECT".into()],
            })
            .collect(),
        }],
    );
}

#[test]
fn database_change_matches_its_fixture() {
    check_input_fixture(
        "database-change",
        &[
            DatabaseChange::Create {
                name: "shop".into(),
                owner: Some("app".into()),
                encoding: Some("UTF8".into()),
            },
            DatabaseChange::Create {
                name: "plain".into(),
                owner: None,
                encoding: None,
            },
            DatabaseChange::Drop { name: "old".into() },
        ],
    );
}

#[test]
fn user_change_matches_its_fixture() {
    let user = UserRef {
        name: "report".into(),
        host: Some("%".into()),
    };
    check_input_fixture(
        "user-change",
        &[
            UserChange::Create {
                user: user.clone(),
                password: "s3cret".into(),
                read_only: true,
            },
            UserChange::SetPassword {
                user: UserRef {
                    name: "app".into(),
                    host: None,
                },
                password: "n3w".into(),
            },
            UserChange::Grant {
                user: user.clone(),
                scope: GrantScope::Database {
                    database: "shop".into(),
                },
                privileges: vec!["SELECT".into()],
            },
            UserChange::Revoke {
                user,
                scope: GrantScope::Global,
                privileges: vec!["PROCESS".into()],
            },
        ],
    );
}
