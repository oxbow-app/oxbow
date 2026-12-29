//! The app's services over a real SQLite file: browsing pages, grid edits, imports and schema changes, the
//! paths that write engine-specific SQL. No server needed.

#![cfg(feature = "contract-tests")]

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

mod keyset_support;

use oxbow_lib::ddl::{ColumnDef, SchemaChange, apply_schema_changes};
use oxbow_lib::domain::{
    Cell, ColumnMeta, ConnectionConfig, EngineKind, ReferentialAction, TableView, TlsMode,
};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent, SourcesSink};
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::edits::{PendingChange, TableRef, apply_edits};
use oxbow_lib::import::{
    ColumnMapping, ImportOptions, ImportTarget, NewTableColumn, import_rows, open_file,
    preview_file,
};
use oxbow_lib::sessions::{
    BufferCharge, BufferingSink, CursorCommand, CursorState, MemoryBudget, PageRequest,
    TableTarget, browse_table, edit_target, execute_buffered,
};
use tempfile::NamedTempFile;

const ENGINE: EngineKind = EngineKind::Sqlite;

async fn connect() -> (NamedTempFile, Box<dyn Session>) {
    let file = NamedTempFile::new().unwrap();
    let config = ConnectionConfig {
        id: "it-sqlite-real-use".into(),
        name: "Integration SQLite".into(),
        engine: ENGINE,
        host: String::new(),
        port: 0,
        user: String::new(),
        database: Some(file.path().to_string_lossy().into_owned()),
        tls: TlsMode::Disable,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    };
    let session = SqliteConnector::new().connect(&config, None).await.unwrap();
    (file, session)
}

async fn rows(session: &dyn Session, sql: &str) -> Vec<Vec<Cell>> {
    let sink = RecordingSink::default();
    session
        .execute(sql, &[], &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error}"));
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect()
}

fn column(name: &str, data_type: &str) -> ColumnDef {
    ColumnDef {
        name: name.into(),
        data_type: data_type.into(),
        nullable: true,
        default: None,
        auto_increment: false,
        on_update: None,
        comment: None,
        collation: None,
    }
}

trait NotNull {
    fn not_null(self) -> Self;
}

impl NotNull for ColumnDef {
    fn not_null(mut self) -> Self {
        self.nullable = false;
        self
    }
}

#[tokio::test]
async fn a_table_browses_in_pages() {
    let (_file, session) = connect().await;
    rows(
        session.as_ref(),
        "CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT)",
    )
    .await;
    rows(
        session.as_ref(),
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 30) \
         INSERT INTO t SELECT i, 'x' FROM n",
    )
    .await;
    let sink = RecordingSink::default();

    browse_table(
        session.as_ref(),
        ENGINE,
        TableTarget {
            schema: "main",
            table: "t",
            view: &TableView::default(),
        },
        PageRequest {
            offset: 10,
            page_size: Some(5),
            cursor: None,
        },
        &sink,
    )
    .await
    .unwrap();

    let page: Vec<_> = sink
        .events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect();
    assert_eq!(page.first().map(|row| row[0].clone()), Some(Cell::Int(11)));
    assert!(page.len() >= 5);
}

#[tokio::test]
async fn grid_edits_commit_together_and_a_failure_undoes_them() {
    let (_file, session) = connect().await;
    rows(
        session.as_ref(),
        "CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
    )
    .await;
    let table = TableRef {
        schema: Some("main".into()),
        table: "t".into(),
    };
    let insert = |id: i64, name: &str| PendingChange::Insert {
        values: vec![
            ("id".into(), Cell::Int(id)),
            ("name".into(), Cell::Text(name.into())),
        ],
    };

    apply_edits(
        session.as_ref(),
        ENGINE,
        &table,
        &[
            insert(1, "a"),
            insert(2, "b"),
            PendingChange::Update {
                key: vec![("id".into(), Cell::Int(1))],
                set: vec![("name".into(), Cell::Text("renamed".into()))],
                defaults: Vec::new(),
            },
        ],
    )
    .await
    .expect("the edits apply");
    let failed = apply_edits(
        session.as_ref(),
        ENGINE,
        &table,
        &[insert(3, "c"), insert(1, "duplicate key")],
    )
    .await;

    assert!(failed.is_err(), "{failed:?}");
    assert_eq!(
        rows(session.as_ref(), "SELECT id, name FROM t ORDER BY id").await,
        vec![
            vec![Cell::Int(1), Cell::Text("renamed".into())],
            vec![Cell::Int(2), Cell::Text("b".into())],
        ]
    );
}

#[tokio::test]
async fn a_csv_imports_into_a_new_table_with_the_suggested_types() {
    let (_session_file, session) = connect().await;
    let mut csv = tempfile::Builder::new().suffix(".csv").tempfile().unwrap();
    csv.write_all(
        b"id,name,active,born,price\n1,ana,true,2026-11-01,1.50\n2,luz,false,2026-11-02,2.25\n",
    )
    .unwrap();
    let preview = preview_file(csv.path(), &ImportOptions::default(), ENGINE).unwrap();
    let columns: Vec<NewTableColumn> = preview
        .columns
        .iter()
        .map(|column| NewTableColumn {
            source: column.name.clone(),
            name: column.name.clone(),
            data_type: column.suggested_type.clone(),
        })
        .collect();
    let opened = open_file(csv.path(), &ImportOptions::default()).unwrap();

    import_rows(
        session.as_ref(),
        ENGINE,
        opened.reader,
        &ImportTarget::NewTable {
            schema: "main".into(),
            table: "people".into(),
            columns,
            primary_key: Vec::new(),
        },
        &AtomicBool::new(false),
        &|_| {},
    )
    .await
    .expect("the file imports");

    assert_eq!(
        rows(
            session.as_ref(),
            "SELECT id, name, active, born FROM people ORDER BY id"
        )
        .await[0],
        vec![
            Cell::Int(1),
            Cell::Text("ana".into()),
            Cell::Bool(true),
            Cell::Date("2026-11-01".into()),
        ]
    );
}

#[tokio::test]
async fn a_bad_row_leaves_the_table_as_it_was() {
    let (_session_file, session) = connect().await;
    rows(session.as_ref(), "CREATE TABLE t (id INTEGER PRIMARY KEY)").await;
    let mut csv = tempfile::Builder::new().suffix(".csv").tempfile().unwrap();
    csv.write_all(b"id\n1\n1\n").unwrap();
    let opened = open_file(csv.path(), &ImportOptions::default()).unwrap();

    let result = import_rows(
        session.as_ref(),
        ENGINE,
        opened.reader,
        &ImportTarget::ExistingTable {
            schema: "main".into(),
            table: "t".into(),
            columns: vec![ColumnMapping {
                source: "id".into(),
                target: "id".into(),
            }],
        },
        &AtomicBool::new(false),
        &|_| {},
    )
    .await;

    assert!(result.is_err());
    assert!(rows(session.as_ref(), "SELECT * FROM t").await.is_empty());
}

#[tokio::test]
async fn the_changes_sqlite_can_make_directly_apply_and_read_back() {
    let (_file, session) = connect().await;

    apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[
            SchemaChange::CreateTable {
                table: "t".into(),
                columns: vec![column("id", "INTEGER"), column("a", "TEXT")],
                primary_key: vec!["id".into()],
            },
            SchemaChange::AddColumn {
                table: "t".into(),
                column: column("b", "TEXT"),
            },
            SchemaChange::RenameColumn {
                table: "t".into(),
                column: "a".into(),
                new_name: "c".into(),
            },
            SchemaChange::DropColumn {
                table: "t".into(),
                column: "b".into(),
            },
            SchemaChange::CreateIndex {
                table: "t".into(),
                name: Some("t_c".into()),
                columns: vec!["c".into()],
                unique: true,
            },
            SchemaChange::RenameTable {
                table: "t".into(),
                new_name: "renamed".into(),
            },
        ],
    )
    .await
    .expect("the changes apply");

    let structure = session.table_structure("main", "renamed").await.unwrap();
    let names: Vec<&str> = structure.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["id", "c"]);
    assert_eq!(structure.indexes[0].name, "t_c");
    assert!(structure.indexes[0].unique);
}

/// A file with a parent, a child that references it, an index, a trigger, a view and a `CHECK`.
async fn connect_with_shop() -> (NamedTempFile, Box<dyn Session>) {
    let (file, session) = connect().await;
    for sql in [
        "CREATE TABLE authors (id INTEGER PRIMARY KEY, name VARCHAR(10) CHECK (name <> ''))",
        "CREATE TABLE books (id INTEGER PRIMARY KEY, author_id INTEGER REFERENCES authors (id) ON DELETE CASCADE, \
         title TEXT, price INTEGER, upper_title TEXT GENERATED ALWAYS AS (upper(title)) VIRTUAL)",
        "CREATE TABLE log (what TEXT)",
        "CREATE INDEX books_title ON books (title)",
        "CREATE TRIGGER books_log AFTER INSERT ON books BEGIN INSERT INTO log VALUES (new.title); END",
        "CREATE VIEW titles AS SELECT title FROM books",
        "INSERT INTO authors VALUES (1, 'ana')",
        "INSERT INTO books (id, author_id, title, price) VALUES (1, 1, 'first', 10)",
    ] {
        rows(session.as_ref(), sql).await;
    }
    (file, session)
}

fn alter(table: &str, before: ColumnDef, after: ColumnDef) -> SchemaChange {
    SchemaChange::AlterColumn {
        table: table.into(),
        before,
        after,
    }
}

#[tokio::test]
async fn changing_a_column_keeps_rows_indexes_triggers_views_and_references() {
    let (_file, session) = connect_with_shop().await;
    let mut after = column("price", "REAL").not_null();
    after.default = Some("0".into());

    apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[alter("books", column("price", "INTEGER"), after)],
    )
    .await
    .expect("the column changes");

    let structure = session.table_structure("main", "books").await.unwrap();
    let price = structure
        .columns
        .iter()
        .find(|c| c.name == "price")
        .unwrap();
    assert_eq!(price.data_type, "REAL");
    assert!(!price.nullable);
    assert_eq!(price.default.as_deref(), Some("0"));
    assert_eq!(structure.indexes[0].name, "books_title");
    assert_eq!(structure.triggers[0].name, "books_log");
    assert_eq!(structure.foreign_keys[0].referenced_table, "authors");
    assert_eq!(
        rows(
            session.as_ref(),
            "SELECT id, title, price, upper_title FROM books"
        )
        .await,
        vec![vec![
            Cell::Int(1),
            Cell::Text("first".into()),
            Cell::Float(10.0),
            Cell::Text("FIRST".into()),
        ]]
    );
    assert_eq!(
        rows(session.as_ref(), "SELECT * FROM titles").await.len(),
        1
    );
    rows(
        session.as_ref(),
        "INSERT INTO books (id, title) VALUES (2, 'second')",
    )
    .await;
    // The first insert and this one: the copy fired nothing, and the trigger is back.
    assert_eq!(rows(session.as_ref(), "SELECT * FROM log").await.len(), 2);
    assert_eq!(
        rows(session.as_ref(), "PRAGMA foreign_keys").await,
        vec![vec![Cell::Int(1)]]
    );
}

#[tokio::test]
async fn changing_a_referenced_table_does_not_touch_the_rows_that_reference_it() {
    let (_file, session) = connect_with_shop().await;

    apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[alter(
            "authors",
            column("name", "VARCHAR(10)"),
            column("name", "TEXT"),
        )],
    )
    .await
    .expect("the column changes");

    assert_eq!(
        rows(session.as_ref(), "SELECT id FROM books").await.len(),
        1
    );
    let authors = session.table_structure("main", "authors").await.unwrap();
    assert!(
        authors.ddl.contains("CHECK (name <> '')"),
        "{}",
        authors.ddl
    );
    assert_eq!(authors.referenced_by[0].table, "books");
    assert!(
        session
            .execute("DELETE FROM authors", &[], &RecordingSink::default())
            .await
            .is_ok()
    );
    assert!(
        rows(session.as_ref(), "SELECT id FROM books")
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn a_change_that_cannot_hold_the_rows_leaves_everything_as_it_was() {
    let (_file, session) = connect_with_shop().await;
    rows(
        session.as_ref(),
        "INSERT INTO books (id, title) VALUES (2, NULL)",
    )
    .await;
    let before = session.table_structure("main", "books").await.unwrap();

    let result = apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[
            SchemaChange::AddColumn {
                table: "books".into(),
                column: column("extra", "TEXT"),
            },
            alter(
                "books",
                column("title", "TEXT"),
                column("title", "TEXT").not_null(),
            ),
        ],
    )
    .await;

    assert!(result.is_err());
    let after = session.table_structure("main", "books").await.unwrap();
    assert_eq!(before.columns, after.columns);
    assert_eq!(before.ddl, after.ddl);
    assert_eq!(
        rows(session.as_ref(), "SELECT id FROM books").await.len(),
        2
    );
    assert_eq!(
        rows(session.as_ref(), "PRAGMA foreign_keys").await,
        vec![vec![Cell::Int(1)]]
    );
}

#[tokio::test]
async fn dropping_a_key_or_indexed_column_takes_its_index_and_keeps_the_rows() {
    let (_file, session) = connect_with_shop().await;
    rows(
        session.as_ref(),
        "CREATE TABLE tags (a TEXT, b TEXT UNIQUE, c TEXT, PRIMARY KEY (a, c))",
    )
    .await;
    rows(session.as_ref(), "CREATE INDEX tags_c ON tags (c)").await;
    rows(session.as_ref(), "INSERT INTO tags VALUES ('1', '2', '3')").await;
    let drop = |column: &str| SchemaChange::DropColumn {
        table: "tags".into(),
        column: column.into(),
    };

    apply_schema_changes(session.as_ref(), ENGINE, "main", &[drop("c"), drop("b")])
        .await
        .expect("the columns drop");

    let tags = session.table_structure("main", "tags").await.unwrap();
    assert_eq!(tags.columns.len(), 1);
    assert!(tags.indexes.is_empty());
    assert_eq!(
        rows(session.as_ref(), "SELECT * FROM tags").await,
        vec![vec![Cell::Text("1".into())]]
    );
}

#[tokio::test]
async fn a_column_a_trigger_or_view_uses_is_not_dropped() {
    let (_file, session) = connect_with_shop().await;

    let result = apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[SchemaChange::DropColumn {
            table: "books".into(),
            column: "title".into(),
        }],
    )
    .await;

    assert!(result.is_err());
    assert_eq!(
        session
            .table_structure("main", "books")
            .await
            .unwrap()
            .columns
            .len(),
        5
    );
}

#[tokio::test]
async fn a_rebuild_keeps_the_autoincrement_counter_and_names_and_checks_show() {
    let (_file, session) = connect().await;
    for sql in [
        "CREATE TABLE p (id INTEGER PRIMARY KEY)",
        "CREATE TABLE t (id INTEGER PRIMARY KEY AUTOINCREMENT, a TEXT CHECK (a <> ''), pid INTEGER, \
         CONSTRAINT to_p FOREIGN KEY (pid) REFERENCES p (id))",
        "INSERT INTO t (id, a) VALUES (50, 'x')",
        "DELETE FROM t",
    ] {
        rows(session.as_ref(), sql).await;
    }

    apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[alter("t", column("a", "TEXT"), column("a", "VARCHAR(5)"))],
    )
    .await
    .expect("the column changes");
    rows(session.as_ref(), "INSERT INTO t (a) VALUES ('y')").await;

    assert_eq!(
        rows(session.as_ref(), "SELECT id FROM t").await,
        vec![vec![Cell::Int(51)]]
    );
    let structure = session.table_structure("main", "t").await.unwrap();
    assert_eq!(structure.foreign_keys[0].name, "to_p");
    assert_eq!(structure.checks[0].expression, "a <> ''");

    apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[SchemaChange::DropForeignKey {
            table: "t".into(),
            name: "to_p".into(),
        }],
    )
    .await
    .expect("the named key drops");
    assert!(
        session
            .table_structure("main", "t")
            .await
            .unwrap()
            .foreign_keys
            .is_empty()
    );
}

#[tokio::test]
async fn a_new_table_from_the_diagram_numbers_its_rows() {
    let (_file, session) = connect().await;
    let mut key = column("id", "INTEGER").not_null();
    key.auto_increment = true;

    apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[SchemaChange::CreateTable {
            table: "t".into(),
            columns: vec![key, column("a", "TEXT")],
            primary_key: vec!["id".into()],
        }],
    )
    .await
    .expect("the table is created");
    rows(session.as_ref(), "INSERT INTO t (a) VALUES ('x')").await;

    assert_eq!(
        rows(session.as_ref(), "SELECT id FROM t").await,
        vec![vec![Cell::Int(1)]]
    );
}

#[tokio::test]
async fn foreign_keys_add_and_drop_and_a_broken_one_is_refused() {
    let (_file, session) = connect_with_shop().await;
    let add = |table: &str, column: &str, target: &str| SchemaChange::AddForeignKey {
        table: table.into(),
        name: None,
        columns: vec![column.into()],
        referenced_table: target.into(),
        referenced_columns: vec!["id".into()],
        on_update: ReferentialAction::NoAction,
        on_delete: ReferentialAction::Cascade,
    };
    rows(
        session.as_ref(),
        "CREATE TABLE notes (id INTEGER PRIMARY KEY, book_id INTEGER)",
    )
    .await;
    rows(session.as_ref(), "INSERT INTO notes VALUES (1, 1)").await;

    apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[add("notes", "book_id", "books")],
    )
    .await
    .expect("the key is added");
    let notes = session.table_structure("main", "notes").await.unwrap();
    assert_eq!(notes.foreign_keys[0].referenced_table, "books");

    apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[SchemaChange::DropForeignKey {
            table: "notes".into(),
            name: notes.foreign_keys[0].name.clone(),
        }],
    )
    .await
    .expect("the key is dropped");
    assert!(
        session
            .table_structure("main", "notes")
            .await
            .unwrap()
            .foreign_keys
            .is_empty()
    );

    rows(session.as_ref(), "UPDATE notes SET book_id = 99").await;
    let broken = apply_schema_changes(
        session.as_ref(),
        ENGINE,
        "main",
        &[add("notes", "book_id", "books")],
    )
    .await;
    assert!(broken.is_err());
    assert!(
        session
            .table_structure("main", "notes")
            .await
            .unwrap()
            .foreign_keys
            .is_empty()
    );
}

/// A recursive count with more rows than the cap below and than one batch.
const COUNT_SQL: &str = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 3000) SELECT i FROM n";

#[tokio::test]
async fn a_run_paused_at_the_cap_reads_on_and_a_closed_one_frees_the_session() {
    let (_file, session) = connect().await;
    let session: Arc<dyn Session> = Arc::from(session);
    let start = || {
        let (sink, remote) = BufferingSink::new(
            Arc::new(RecordingSink::default()),
            BufferCharge::new(Arc::new(MemoryBudget::default())),
            Arc::new(|_| {}),
            1000,
            None,
            Duration::from_secs(60),
        );
        let task = tokio::spawn(execute_buffered(
            Arc::clone(&session),
            COUNT_SQL.to_owned(),
            Vec::new(),
            None,
            Arc::clone(&sink),
            (),
        ));
        (sink, remote, task)
    };

    let (sink, mut remote, task) = start();
    assert_eq!(remote.settled(0).await, CursorState::Paused(1));
    assert_eq!(sink.take_rows().len(), 1000);
    remote.send(CursorCommand::Fetch {
        rows: None,
        progress: Arc::new(|_| {}),
    });
    assert_eq!(remote.settled(1).await, CursorState::Finished);
    let rest = sink.take_rows();
    assert_eq!(rest.len(), 2000);
    assert_eq!(rest.last(), Some(&vec![Cell::Int(3000)]));
    assert!(!task.await.unwrap().0.unwrap().stopped_early);

    let (_sink, mut remote, task) = start();
    assert_eq!(remote.settled(0).await, CursorState::Paused(1));
    remote.send(CursorCommand::Close);
    assert!(task.await.unwrap().0.unwrap().stopped_early);
    assert_eq!(rows(&*session, "SELECT 1").await, vec![vec![Cell::Int(1)]]);
}

/// The columns of `sql` as the editor's buffer reads them, sources and keys included.
async fn editor_columns(session: &dyn Session, sql: &str) -> Vec<ColumnMeta> {
    let sink = SourcesSink::default();
    session
        .execute(sql, &[], &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    match sink.0.events().into_iter().next() {
        Some(SinkEvent::Columns(columns)) => columns,
        _ => panic!("columns come first"),
    }
}

#[tokio::test]
async fn an_editor_result_from_one_table_is_edited_through_its_key() {
    let (_file, session) = {
        let (file, session) = connect().await;
        rows(
            &*session,
            "CREATE TABLE it_edit_target (id INTEGER PRIMARY KEY, name TEXT)",
        )
        .await;
        rows(&*session, "INSERT INTO it_edit_target VALUES (1, 'first')").await;
        (file, session)
    };
    let sql = "SELECT id, name AS label FROM it_edit_target";

    let target = edit_target(ENGINE, sql, &editor_columns(&*session, sql).await)
        .expect("one table with its key is editable");
    assert_eq!(target.table, "it_edit_target");
    assert_eq!(target.columns, ["id", "name"]);
    assert_eq!(target.key_columns, ["id"]);
    let table = TableRef {
        schema: Some(target.schema),
        table: target.table,
    };
    apply_edits(
        &*session,
        ENGINE,
        &table,
        &[PendingChange::Update {
            key: vec![("id".into(), Cell::Int(1))],
            set: vec![("name".into(), Cell::Text("edited".into()))],
            defaults: Vec::new(),
        }],
    )
    .await
    .unwrap();

    let computed = "SELECT id, upper(name) AS shout FROM it_edit_target";
    assert_eq!(
        edit_target(ENGINE, computed, &editor_columns(&*session, computed).await),
        None
    );
    let sink = RecordingSink::default();
    session
        .execute("SELECT name FROM it_edit_target WHERE id = 1", &[], &sink)
        .await
        .unwrap();
    assert!(
        sink.events()
            .into_iter()
            .any(|event| matches!(event, SinkEvent::Rows(rows) if rows == vec![vec![Cell::Text("edited".into())]]))
    );
}

#[tokio::test]
async fn pages_read_by_key_match_the_offset_pages() {
    let (_file, session) = connect().await;
    keyset_support::create_table(&*session).await;

    keyset_support::check_keyset_pages(&*session, ENGINE, "main").await;
    keyset_support::check_short_page_before(&*session, ENGINE, "main").await;
    keyset_support::check_short_last_page(&*session, ENGINE, "main").await;
}
