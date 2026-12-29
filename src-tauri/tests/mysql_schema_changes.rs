//! `apply_schema_changes` against a real MySQL on `localhost:33069` (user, password and database `oxbow`):
//! each kind of change applied and read back with `schema_diagram`, and a failing batch that keeps the
//! changes before it (MySQL commits each DDL statement). The `oxbow` user cannot create databases, so every
//! test works on tables with its own prefix in `oxbow`, and they run in parallel. Run with the server up:
//!
//! `cargo test --all-features --test mysql_schema_changes -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use oxbow_lib::ddl::{ApplySchemaChangesError, apply_schema_changes};
use oxbow_lib::ddl::{ColumnDef, SchemaChange};
use oxbow_lib::domain::{
    ConnectionConfig, DiagramTable, DriverError, EngineKind, ReferentialAction, SchemaDiagram,
    TlsMode,
};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::{Connector, Session};

const PASSWORD: &str = "oxbow";
const SCHEMA: &str = "oxbow";

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-schema-changes".into(),
        name: "Integration schema changes".into(),
        engine: mysql_target::engine(),
        host: "localhost".into(),
        port: mysql_target::port(),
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

/// A session after dropping `tables`, left by an earlier run (list referencing tables first).
async fn without_tables(tables: &[&str]) -> Box<dyn Session> {
    let session = mysql_target::connector()
        .connect(&config(), Some(PASSWORD))
        .await
        .expect("the integration database is reachable");
    for table in tables {
        run(session.as_ref(), &format!("DROP TABLE IF EXISTS {table}")).await;
    }
    session
}

async fn apply(
    session: &dyn Session,
    changes: &[SchemaChange],
) -> Result<(), ApplySchemaChangesError> {
    apply_schema_changes(session, EngineKind::MySql, SCHEMA, changes).await
}

/// The diagram, with column types as MySQL 8 spells them (see `mysql_target::declared`).
async fn diagram(session: &dyn Session) -> SchemaDiagram {
    let mut diagram = session.schema_diagram(SCHEMA).await.unwrap();
    for column in diagram
        .tables
        .iter_mut()
        .flat_map(|table| table.columns.iter_mut())
    {
        column.data_type = mysql_target::declared(&column.data_type);
    }
    diagram
}

fn table<'a>(diagram: &'a SchemaDiagram, name: &str) -> Option<&'a DiagramTable> {
    diagram.tables.iter().find(|table| table.name == name)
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

/// `(name, type, nullable, default)` of each column of `name`.
fn columns<'a>(
    diagram: &'a SchemaDiagram,
    name: &str,
) -> Vec<(&'a str, &'a str, bool, Option<&'a str>)> {
    table(diagram, name)
        .unwrap_or_else(|| panic!("{name} is in the diagram"))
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
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_new_table_has_its_columns_and_primary_key() {
    let session = without_tables(&["sc_create_people"]).await;

    apply(
        session.as_ref(),
        &[SchemaChange::CreateTable {
            table: "sc_create_people".into(),
            columns: vec![
                ColumnDef {
                    auto_increment: true,
                    ..column("id", "bigint", false)
                },
                ColumnDef {
                    default: Some("'anonymous'".into()),
                    ..column("name", "varchar(80)", false)
                },
            ],
            primary_key: vec!["id".into()],
        }],
    )
    .await
    .unwrap();

    let diagram = diagram(session.as_ref()).await;
    assert_eq!(
        columns(&diagram, "sc_create_people"),
        [
            ("id", "bigint", false, None),
            ("name", "varchar(80)", false, Some("'anonymous'")),
        ]
    );
    let people = table(&diagram, "sc_create_people").unwrap();
    assert_eq!(people.primary_key.as_ref().unwrap().columns, ["id"]);
    assert!(people.columns[0].identity.is_some(), "id is auto-increment");
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn columns_are_added_renamed_altered_and_dropped() {
    let session = without_tables(&["sc_columns_items"]).await;
    run(
        session.as_ref(),
        "CREATE TABLE sc_columns_items (id int PRIMARY KEY, code text, old text)",
    )
    .await;

    apply(
        session.as_ref(),
        &[
            SchemaChange::AddColumn {
                table: "sc_columns_items".into(),
                column: column("price", "decimal(10,2)", true),
            },
            SchemaChange::RenameColumn {
                table: "sc_columns_items".into(),
                column: "code".into(),
                new_name: "sku".into(),
            },
            SchemaChange::AlterColumn {
                table: "sc_columns_items".into(),
                before: column("sku", "text", true),
                after: ColumnDef {
                    default: Some("'none'".into()),
                    ..column("sku", "varchar(20)", false)
                },
            },
            SchemaChange::DropColumn {
                table: "sc_columns_items".into(),
                column: "old".into(),
            },
        ],
    )
    .await
    .unwrap();

    assert_eq!(
        columns(&diagram(session.as_ref()).await, "sc_columns_items"),
        [
            ("id", "int", false, None),
            ("sku", "varchar(20)", false, Some("'none'")),
            ("price", "decimal(10,2)", true, None),
        ]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn modify_column_keeps_auto_increment_and_comment() {
    let session = without_tables(&["sc_modify_items"]).await;
    run(
        session.as_ref(),
        "CREATE TABLE sc_modify_items (id int AUTO_INCREMENT PRIMARY KEY COMMENT 'the key')",
    )
    .await;
    let before = ColumnDef {
        auto_increment: true,
        comment: Some("the key".into()),
        ..column("id", "int", false)
    };

    apply(
        session.as_ref(),
        &[SchemaChange::AlterColumn {
            table: "sc_modify_items".into(),
            after: ColumnDef {
                data_type: "bigint".into(),
                ..before.clone()
            },
            before,
        }],
    )
    .await
    .unwrap();

    let diagram = diagram(session.as_ref()).await;
    let id = &table(&diagram, "sc_modify_items").unwrap().columns[0];
    assert_eq!(id.data_type, "bigint");
    assert!(id.identity.is_some(), "still auto-increment");
    assert_eq!(id.comment.as_deref(), Some("the key"));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn tables_are_renamed_and_dropped() {
    let session = without_tables(&["sc_tables_drafts", "sc_tables_posts", "sc_tables_old"]).await;
    run(session.as_ref(), "CREATE TABLE sc_tables_drafts (id int)").await;
    run(session.as_ref(), "CREATE TABLE sc_tables_old (id int)").await;

    apply(
        session.as_ref(),
        &[
            SchemaChange::RenameTable {
                table: "sc_tables_drafts".into(),
                new_name: "sc_tables_posts".into(),
            },
            SchemaChange::DropTable {
                table: "sc_tables_old".into(),
            },
        ],
    )
    .await
    .unwrap();

    let diagram = diagram(session.as_ref()).await;
    assert!(table(&diagram, "sc_tables_posts").is_some());
    assert!(table(&diagram, "sc_tables_drafts").is_none());
    assert!(table(&diagram, "sc_tables_old").is_none());
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn foreign_keys_and_indexes_are_added_and_dropped() {
    let session = without_tables(&["sc_keys_orders", "sc_keys_people"]).await;
    run(
        session.as_ref(),
        "CREATE TABLE sc_keys_people (id int PRIMARY KEY, email varchar(120))",
    )
    .await;
    run(
        session.as_ref(),
        "CREATE TABLE sc_keys_orders (id int PRIMARY KEY, person_id int)",
    )
    .await;

    apply(
        session.as_ref(),
        &[
            SchemaChange::AddForeignKey {
                table: "sc_keys_orders".into(),
                name: None,
                columns: vec!["person_id".into()],
                referenced_table: "sc_keys_people".into(),
                referenced_columns: vec!["id".into()],
                on_update: ReferentialAction::NoAction,
                on_delete: ReferentialAction::Cascade,
            },
            SchemaChange::CreateIndex {
                table: "sc_keys_people".into(),
                name: None,
                columns: vec!["email".into()],
                unique: true,
            },
        ],
    )
    .await
    .unwrap();

    let added = diagram(session.as_ref()).await;
    let foreign_key = added
        .foreign_keys
        .iter()
        .find(|key| key.table == "sc_keys_orders")
        .expect("the new foreign key is listed");
    assert_eq!(foreign_key.name, "sc_keys_orders_person_id_fkey");
    assert_eq!(foreign_key.columns, ["person_id"]);
    assert_eq!(foreign_key.referenced_table, "sc_keys_people");
    assert_eq!(foreign_key.referenced_columns, ["id"]);
    assert_eq!(foreign_key.on_delete, ReferentialAction::Cascade);
    let index = table(&added, "sc_keys_people")
        .unwrap()
        .indexes
        .iter()
        .find(|index| index.name == "sc_keys_people_email_key")
        .expect("the new index is listed");
    assert!(index.unique);
    assert_eq!(index.columns, ["email"]);

    apply(
        session.as_ref(),
        &[
            SchemaChange::DropForeignKey {
                table: "sc_keys_orders".into(),
                name: "sc_keys_orders_person_id_fkey".into(),
            },
            SchemaChange::DropIndex {
                table: "sc_keys_people".into(),
                name: "sc_keys_people_email_key".into(),
            },
        ],
    )
    .await
    .unwrap();

    let dropped = diagram(session.as_ref()).await;
    assert!(
        dropped
            .foreign_keys
            .iter()
            .all(|key| key.table != "sc_keys_orders")
    );
    assert!(
        table(&dropped, "sc_keys_people")
            .unwrap()
            .indexes
            .iter()
            .all(|index| index.name != "sc_keys_people_email_key")
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_failing_change_keeps_the_changes_before_it() {
    let session = without_tables(&["sc_partial_people"]).await;

    let result = apply(
        session.as_ref(),
        &[
            SchemaChange::CreateTable {
                table: "sc_partial_people".into(),
                columns: vec![column("id", "int", false)],
                primary_key: vec!["id".into()],
            },
            SchemaChange::AddColumn {
                table: "sc_partial_missing".into(),
                column: column("note", "text", true),
            },
            SchemaChange::AddColumn {
                table: "sc_partial_people".into(),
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
                applied: 1,
                source: DriverError::Query { .. }
            })
        ),
        "{result:?}"
    );
    assert_eq!(
        columns(&diagram(session.as_ref()).await, "sc_partial_people"),
        [("id", "int", false, None)]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_tables_changes_share_one_statement_so_a_failure_applies_none_of_them() {
    let session = without_tables(&["sc_joined_people"]).await;
    run(
        session.as_ref(),
        "CREATE TABLE sc_joined_people (id int PRIMARY KEY)",
    )
    .await;

    let result = apply(
        session.as_ref(),
        &[
            SchemaChange::AddColumn {
                table: "sc_joined_people".into(),
                column: column("note", "text", true),
            },
            SchemaChange::DropColumn {
                table: "sc_joined_people".into(),
                column: "missing".into(),
            },
        ],
    )
    .await;

    assert!(
        matches!(
            result,
            Err(ApplySchemaChangesError::ChangeFailed {
                index: 0,
                last: 1,
                applied: 0,
                source: DriverError::Query { .. }
            })
        ),
        "{result:?}"
    );
    assert_eq!(
        columns(&diagram(session.as_ref()).await, "sc_joined_people"),
        [("id", "int", false, None)]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_new_column_with_its_index_and_foreign_key_is_one_statement() {
    let session = without_tables(&["sc_joined_orders", "sc_joined_users"]).await;
    run(
        session.as_ref(),
        "CREATE TABLE sc_joined_users (id int PRIMARY KEY)",
    )
    .await;
    run(
        session.as_ref(),
        "CREATE TABLE sc_joined_orders (id int PRIMARY KEY)",
    )
    .await;

    apply(
        session.as_ref(),
        &[
            SchemaChange::AddColumn {
                table: "sc_joined_orders".into(),
                column: column("user_id", "int", true),
            },
            SchemaChange::CreateIndex {
                table: "sc_joined_orders".into(),
                name: None,
                columns: vec!["user_id".into()],
                unique: false,
            },
            SchemaChange::AddForeignKey {
                table: "sc_joined_orders".into(),
                name: None,
                columns: vec!["user_id".into()],
                referenced_table: "sc_joined_users".into(),
                referenced_columns: vec!["id".into()],
                on_update: ReferentialAction::NoAction,
                on_delete: ReferentialAction::Cascade,
            },
        ],
    )
    .await
    .unwrap();

    let diagram = diagram(session.as_ref()).await;
    let orders = diagram
        .tables
        .iter()
        .find(|table| table.name == "sc_joined_orders")
        .unwrap();
    assert!(
        orders
            .indexes
            .iter()
            .any(|index| index.name == "sc_joined_orders_user_id_idx")
    );
    assert_eq!(
        diagram
            .foreign_keys
            .iter()
            .filter(|key| key.table == "sc_joined_orders")
            .count(),
        1
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn modify_column_keeps_a_collation_other_than_the_table_one() {
    let session = without_tables(&["sc_collation_items"]).await;
    run(
        session.as_ref(),
        "CREATE TABLE sc_collation_items (code varchar(40) COLLATE utf8mb4_bin NOT NULL)",
    )
    .await;
    let read = diagram(session.as_ref()).await;
    let code = &table(&read, "sc_collation_items").unwrap().columns[0];
    assert_eq!(code.collation.as_deref(), Some("utf8mb4_bin"));
    let before = ColumnDef {
        collation: code.collation.clone(),
        ..column("code", &code.data_type, false)
    };

    apply(
        session.as_ref(),
        &[SchemaChange::AlterColumn {
            table: "sc_collation_items".into(),
            after: ColumnDef {
                data_type: "varchar(80)".into(),
                ..before.clone()
            },
            before,
        }],
    )
    .await
    .unwrap();

    let read = diagram(session.as_ref()).await;
    let code = &table(&read, "sc_collation_items").unwrap().columns[0];
    assert_eq!(code.data_type, "varchar(80)");
    assert_eq!(code.collation.as_deref(), Some("utf8mb4_bin"));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn table_and_column_comments_are_set_and_removed() {
    let session = without_tables(&["sc_comments_notes"]).await;

    apply(
        session.as_ref(),
        &[
            SchemaChange::CreateTable {
                table: "sc_comments_notes".into(),
                columns: vec![ColumnDef {
                    comment: Some("What it's about".into()),
                    ..column("topic", "text", true)
                }],
                primary_key: Vec::new(),
            },
            SchemaChange::SetTableComment {
                table: "sc_comments_notes".into(),
                comment: Some("Things to remember".into()),
            },
        ],
    )
    .await
    .unwrap();

    let read = diagram(session.as_ref()).await;
    let notes = table(&read, "sc_comments_notes").unwrap();
    assert_eq!(notes.comment.as_deref(), Some("Things to remember"));
    assert_eq!(notes.columns[0].comment.as_deref(), Some("What it's about"));

    apply(
        session.as_ref(),
        &[SchemaChange::SetTableComment {
            table: "sc_comments_notes".into(),
            comment: None,
        }],
    )
    .await
    .unwrap();

    let read = diagram(session.as_ref()).await;
    assert_eq!(table(&read, "sc_comments_notes").unwrap().comment, None);
}
