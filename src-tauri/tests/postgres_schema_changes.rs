//! `apply_schema_changes` against a real PostgreSQL on `localhost:54329` (user, password and database
//! `oxbow`): each kind of change applied and read back with `schema_diagram`, and a failing batch rolled back
//! whole. Every test works in its own schema, so they run in parallel. Run with the server up:
//!
//! `cargo test --all-features --test postgres_schema_changes -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::ddl::{ApplySchemaChangesError, apply_schema_changes};
use oxbow_lib::ddl::{ColumnDef, SchemaChange};
use oxbow_lib::domain::{
    ConnectionConfig, DriverError, EngineKind, ReferentialAction, SchemaDiagram, TlsMode,
};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};

const PASSWORD: &str = "oxbow";

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-schema-changes".into(),
        name: "Integration schema changes".into(),
        engine: EngineKind::Postgres,
        host: "localhost".into(),
        port: 54329,
        user: "oxbow".into(),
        database: Some("oxbow".into()),
        tls: TlsMode::Prefer,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

async fn run(session: &dyn Session, sql: &str) {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
}

/// A session with `schema` created empty, after dropping what an earlier run left.
async fn fresh_schema(schema: &str) -> Box<dyn Session> {
    let session = PostgresConnector::new()
        .connect(&config(), Some(PASSWORD))
        .await
        .expect("the integration database is reachable");
    run(
        session.as_ref(),
        &format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
    )
    .await;
    run(session.as_ref(), &format!("CREATE SCHEMA {schema}")).await;
    session
}

async fn apply(
    session: &dyn Session,
    schema: &str,
    changes: &[SchemaChange],
) -> Result<(), ApplySchemaChangesError> {
    apply_schema_changes(session, EngineKind::Postgres, schema, changes).await
}

async fn diagram(session: &dyn Session, schema: &str) -> SchemaDiagram {
    session.schema_diagram(schema).await.unwrap()
}

fn column(name: &str, data_type: &str, nullable: bool) -> ColumnDef {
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

fn create_table(table: &str, columns: Vec<ColumnDef>, primary_key: &[&str]) -> SchemaChange {
    SchemaChange::CreateTable {
        table: table.into(),
        columns,
        primary_key: primary_key.iter().map(|&name| name.into()).collect(),
    }
}

fn table_names(diagram: &SchemaDiagram) -> Vec<&str> {
    diagram
        .tables
        .iter()
        .map(|table| table.name.as_str())
        .collect()
}

/// `(name, type, nullable, default)` of each column of `table`.
fn columns<'a>(
    diagram: &'a SchemaDiagram,
    table: &str,
) -> Vec<(&'a str, &'a str, bool, Option<&'a str>)> {
    let table = diagram
        .tables
        .iter()
        .find(|candidate| candidate.name == table)
        .unwrap_or_else(|| panic!("{table} is in the diagram"));
    table
        .columns
        .iter()
        .map(|column| {
            (
                column.name.as_str(),
                column.data_type.as_str(),
                column.nullable,
                column.default.as_deref(),
            )
        })
        .collect()
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_new_table_has_its_columns_and_primary_key() {
    let schema = "schema_changes_it_create";
    let session = fresh_schema(schema).await;

    apply(
        session.as_ref(),
        schema,
        &[create_table(
            "people",
            vec![
                column("id", "bigint", false),
                ColumnDef {
                    default: Some("'anonymous'".into()),
                    ..column("name", "varchar(80)", false)
                },
            ],
            &["id"],
        )],
    )
    .await
    .unwrap();

    let diagram = diagram(session.as_ref(), schema).await;
    assert_eq!(
        columns(&diagram, "people"),
        [
            ("id", "bigint", false, None),
            (
                "name",
                "character varying(80)",
                false,
                Some("'anonymous'::character varying")
            ),
        ]
    );
    let primary_key = diagram.tables[0].primary_key.as_ref().unwrap();
    assert_eq!(primary_key.columns, ["id"]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn columns_are_added_renamed_altered_and_dropped() {
    let schema = "schema_changes_it_columns";
    let session = fresh_schema(schema).await;
    run(
        session.as_ref(),
        &format!("CREATE TABLE {schema}.items (id integer PRIMARY KEY, code text, old text)"),
    )
    .await;

    apply(
        session.as_ref(),
        schema,
        &[
            SchemaChange::AddColumn {
                table: "items".into(),
                column: column("price", "numeric(10,2)", true),
            },
            SchemaChange::RenameColumn {
                table: "items".into(),
                column: "code".into(),
                new_name: "sku".into(),
            },
            SchemaChange::AlterColumn {
                table: "items".into(),
                before: column("sku", "text", true),
                after: ColumnDef {
                    default: Some("'none'".into()),
                    ..column("sku", "varchar(20)", false)
                },
            },
            SchemaChange::DropColumn {
                table: "items".into(),
                column: "old".into(),
            },
        ],
    )
    .await
    .unwrap();

    assert_eq!(
        columns(&diagram(session.as_ref(), schema).await, "items"),
        [
            ("id", "integer", false, None),
            (
                "sku",
                "character varying(20)",
                false,
                Some("'none'::character varying")
            ),
            ("price", "numeric(10,2)", true, None),
        ]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_column_type_changes_with_a_cast_of_its_values() {
    let schema = "schema_changes_it_cast";
    let session = fresh_schema(schema).await;
    run(
        session.as_ref(),
        &format!("CREATE TABLE {schema}.items (id integer, qty text)"),
    )
    .await;
    run(
        session.as_ref(),
        &format!("INSERT INTO {schema}.items VALUES (1, '42')"),
    )
    .await;

    apply(
        session.as_ref(),
        schema,
        &[SchemaChange::AlterColumn {
            table: "items".into(),
            before: column("qty", "text", true),
            after: column("qty", "integer", true),
        }],
    )
    .await
    .unwrap();

    assert_eq!(
        columns(&diagram(session.as_ref(), schema).await, "items")[1],
        ("qty", "integer", true, None)
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn tables_are_renamed_and_dropped() {
    let schema = "schema_changes_it_tables";
    let session = fresh_schema(schema).await;
    run(
        session.as_ref(),
        &format!("CREATE TABLE {schema}.drafts (id integer)"),
    )
    .await;
    run(
        session.as_ref(),
        &format!("CREATE TABLE {schema}.old (id integer)"),
    )
    .await;

    apply(
        session.as_ref(),
        schema,
        &[
            SchemaChange::RenameTable {
                table: "drafts".into(),
                new_name: "posts".into(),
            },
            SchemaChange::DropTable {
                table: "old".into(),
            },
        ],
    )
    .await
    .unwrap();

    assert_eq!(
        table_names(&diagram(session.as_ref(), schema).await),
        ["posts"]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn foreign_keys_and_indexes_are_added_and_dropped() {
    let schema = "schema_changes_it_keys";
    let session = fresh_schema(schema).await;
    run(
        session.as_ref(),
        &format!("CREATE TABLE {schema}.people (id integer PRIMARY KEY, email text)"),
    )
    .await;
    run(
        session.as_ref(),
        &format!("CREATE TABLE {schema}.orders (id integer PRIMARY KEY, person_id integer)"),
    )
    .await;

    apply(
        session.as_ref(),
        schema,
        &[
            SchemaChange::AddForeignKey {
                table: "orders".into(),
                name: None,
                columns: vec!["person_id".into()],
                referenced_table: "people".into(),
                referenced_columns: vec!["id".into()],
                on_update: ReferentialAction::NoAction,
                on_delete: ReferentialAction::Cascade,
            },
            SchemaChange::CreateIndex {
                table: "people".into(),
                name: None,
                columns: vec!["email".into()],
                unique: true,
            },
        ],
    )
    .await
    .unwrap();

    let added = diagram(session.as_ref(), schema).await;
    let [foreign_key] = added.foreign_keys.as_slice() else {
        panic!("one foreign key: {:?}", added.foreign_keys);
    };
    assert_eq!(foreign_key.name, "orders_person_id_fkey");
    assert_eq!(foreign_key.table, "orders");
    assert_eq!(foreign_key.columns, ["person_id"]);
    assert_eq!(foreign_key.referenced_table, "people");
    assert_eq!(foreign_key.referenced_columns, ["id"]);
    assert_eq!(foreign_key.on_delete, ReferentialAction::Cascade);
    let people = added.tables.iter().find(|t| t.name == "people").unwrap();
    let index = people
        .indexes
        .iter()
        .find(|index| index.name == "people_email_key")
        .expect("the new index is listed");
    assert!(index.unique);
    assert_eq!(index.columns, ["email"]);

    apply(
        session.as_ref(),
        schema,
        &[
            SchemaChange::DropForeignKey {
                table: "orders".into(),
                name: "orders_person_id_fkey".into(),
            },
            SchemaChange::DropIndex {
                table: "people".into(),
                name: "people_email_key".into(),
            },
        ],
    )
    .await
    .unwrap();

    let dropped = diagram(session.as_ref(), schema).await;
    assert!(dropped.foreign_keys.is_empty());
    let people = dropped.tables.iter().find(|t| t.name == "people").unwrap();
    assert!(
        people
            .indexes
            .iter()
            .all(|index| index.name != "people_email_key")
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_failing_change_rolls_back_the_whole_batch() {
    let schema = "schema_changes_it_rollback";
    let session = fresh_schema(schema).await;

    let result = apply(
        session.as_ref(),
        schema,
        &[
            create_table("people", vec![column("id", "integer", false)], &["id"]),
            SchemaChange::AddColumn {
                table: "missing".into(),
                column: column("note", "text", true),
            },
        ],
    )
    .await;

    assert!(
        matches!(
            result,
            Err(ApplySchemaChangesError::ChangeFailed {
                index: 1,
                last: 1,
                applied: 0,
                source: DriverError::Query { .. }
            })
        ),
        "{result:?}"
    );
    assert!(diagram(session.as_ref(), schema).await.tables.is_empty());
    // The session is out of the failed transaction and usable.
    run(session.as_ref(), "SELECT 1").await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn an_auto_increment_column_numbers_its_rows() {
    let schema = "schema_changes_it_identity";
    let session = fresh_schema(schema).await;

    apply(
        session.as_ref(),
        schema,
        &[create_table(
            "tags",
            vec![
                ColumnDef {
                    auto_increment: true,
                    ..column("id", "bigint", false)
                },
                column("label", "text", true),
            ],
            &["id"],
        )],
    )
    .await
    .unwrap();
    // Without an identity this fails: `id` is NOT NULL and has no default.
    run(
        session.as_ref(),
        &format!("INSERT INTO {schema}.tags (label) VALUES ('a'), ('b')"),
    )
    .await;

    let diagram = diagram(session.as_ref(), schema).await;
    assert!(
        diagram.tables[0].columns[0].identity.is_some(),
        "id is an identity"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_wider_type_keeps_the_column_collation() {
    let schema = "schema_changes_it_collation";
    let session = fresh_schema(schema).await;
    run(
        session.as_ref(),
        &format!("CREATE TABLE {schema}.items (code varchar(40) COLLATE \"C\")"),
    )
    .await;
    let code = diagram(session.as_ref(), schema).await.tables[0].columns[0].clone();
    assert_eq!(code.collation.as_deref(), Some("C"));
    let before = ColumnDef {
        collation: code.collation.clone(),
        ..column("code", &code.data_type, true)
    };

    apply(
        session.as_ref(),
        schema,
        &[SchemaChange::AlterColumn {
            table: "items".into(),
            after: ColumnDef {
                data_type: "varchar(80)".into(),
                ..before.clone()
            },
            before,
        }],
    )
    .await
    .unwrap();

    let code = &diagram(session.as_ref(), schema).await.tables[0].columns[0];
    assert_eq!(code.data_type, "character varying(80)");
    assert_eq!(code.collation.as_deref(), Some("C"));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn table_and_column_comments_are_set_and_removed() {
    let schema = "schema_changes_it_comments";
    let session = fresh_schema(schema).await;

    apply(
        session.as_ref(),
        schema,
        &[
            create_table(
                "notes",
                vec![ColumnDef {
                    comment: Some("What it's about".into()),
                    ..column("topic", "text", true)
                }],
                &[],
            ),
            SchemaChange::SetTableComment {
                table: "notes".into(),
                comment: Some("Things to remember".into()),
            },
        ],
    )
    .await
    .unwrap();

    let notes = diagram(session.as_ref(), schema).await.tables[0].clone();
    assert_eq!(notes.comment.as_deref(), Some("Things to remember"));
    assert_eq!(notes.columns[0].comment.as_deref(), Some("What it's about"));

    let topic = ColumnDef {
        comment: Some("What it's about".into()),
        ..column("topic", "text", true)
    };
    apply(
        session.as_ref(),
        schema,
        &[
            SchemaChange::AlterColumn {
                table: "notes".into(),
                after: ColumnDef {
                    comment: None,
                    ..topic.clone()
                },
                before: topic,
            },
            SchemaChange::SetTableComment {
                table: "notes".into(),
                comment: None,
            },
        ],
    )
    .await
    .unwrap();

    let notes = diagram(session.as_ref(), schema).await.tables[0].clone();
    assert_eq!(notes.comment, None);
    assert_eq!(notes.columns[0].comment, None);
}
