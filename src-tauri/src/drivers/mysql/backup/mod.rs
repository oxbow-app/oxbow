//! `BackupSource` and `RestoreTarget` for MySQL and MariaDB.
//!
//! A backup reads the rows inside a `START TRANSACTION WITH CONSISTENT SNAPSHOT`, so every InnoDB table
//! comes from the same moment. The statements are the server's own `SHOW CREATE`, in `mysqldump`'s order:
//! tables (with their keys, since foreign key checks are off while the file runs) and a stand-in for each
//! view, the rows, then routines, the real views, triggers and events. A restore cannot be undone as a
//! whole: MySQL commits every schema change on its own.

mod script;

use std::collections::HashMap;

use async_trait::async_trait;
use mysql_async::prelude::Queryable;
use mysql_async::{Conn, Row};

use crate::domain::{
    BackupPlan, BackupScope, BackupStatement, BackupTable, DriverError, EngineKind, NotExported,
};
use crate::drivers::{BackupSource, RestoreTarget};

use super::introspection::{session_error, take};
use super::session::MySqlSession;
use super::structure::quote_identifier;
use script::ColumnRow;

/// The mode the file's statements run under, as in `mysqldump`: nothing strict, so a table definition or a
/// row the source server accepted is accepted again, and a 0 in an `AUTO_INCREMENT` column stays 0.
const RESTORE_SQL_MODE: &str = "NO_AUTO_VALUE_ON_ZERO";

/// UTF-8 text, times in UTC (a `TIMESTAMP` is written in the session's zone), and no key checks until
/// every table and row is in.
const PREAMBLE: [&str; 6] = [
    "SET NAMES utf8mb4",
    "SET @OLD_TIME_ZONE = @@TIME_ZONE",
    "SET TIME_ZONE = '+00:00'",
    "SET @OLD_UNIQUE_CHECKS = @@UNIQUE_CHECKS, UNIQUE_CHECKS = 0",
    "SET @OLD_FOREIGN_KEY_CHECKS = @@FOREIGN_KEY_CHECKS, FOREIGN_KEY_CHECKS = 0",
    "SET @OLD_SQL_MODE = @@SQL_MODE, SQL_MODE = 'NO_AUTO_VALUE_ON_ZERO'",
];

const CLOSING: [&str; 4] = [
    "SET SQL_MODE = @OLD_SQL_MODE",
    "SET FOREIGN_KEY_CHECKS = @OLD_FOREIGN_KEY_CHECKS",
    "SET UNIQUE_CHECKS = @OLD_UNIQUE_CHECKS",
    "SET TIME_ZONE = @OLD_TIME_ZONE",
];

const RELATIONS_SQL: &str = "SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES \
                             WHERE TABLE_SCHEMA = DATABASE() ORDER BY TABLE_NAME";

const COLUMNS_SQL: &str = "SELECT TABLE_NAME, COLUMN_NAME, DATA_TYPE, EXTRA FROM information_schema.COLUMNS \
                           WHERE TABLE_SCHEMA = DATABASE() ORDER BY TABLE_NAME, ORDINAL_POSITION";

const ROUTINES_SQL: &str = "SELECT ROUTINE_NAME, ROUTINE_TYPE FROM information_schema.ROUTINES \
                            WHERE ROUTINE_SCHEMA = DATABASE() ORDER BY ROUTINE_TYPE, ROUTINE_NAME";

/// In the order the server fires them, so triggers on the same event are created in that order again.
const TRIGGERS_SQL: &str = "SELECT TRIGGER_NAME FROM information_schema.TRIGGERS \
                            WHERE TRIGGER_SCHEMA = DATABASE() \
                            ORDER BY EVENT_OBJECT_TABLE, ACTION_TIMING, EVENT_MANIPULATION, ACTION_ORDER";

const EVENTS_SQL: &str = "SELECT EVENT_NAME FROM information_schema.EVENTS \
                          WHERE EVENT_SCHEMA = DATABASE() ORDER BY EVENT_NAME";

/// The parts of a plan that depend on what kind of relation each name is.
#[derive(Default)]
struct Relations {
    before_data: Vec<BackupStatement>,
    tables: Vec<BackupTable>,
    after_data: Vec<BackupStatement>,
    views: Vec<BackupStatement>,
    not_exported: Vec<NotExported>,
}

#[async_trait]
impl BackupSource for MySqlSession {
    async fn begin_backup(&self) -> Result<(), DriverError> {
        let mut conn = self.conn.lock().await;
        for statement in [
            "SET SESSION TRANSACTION ISOLATION LEVEL REPEATABLE READ",
            "SET SESSION time_zone = '+00:00'",
            "SET NAMES utf8mb4",
            "START TRANSACTION WITH CONSISTENT SNAPSHOT, READ ONLY",
        ] {
            conn.query_drop(statement).await.map_err(session_error)?;
        }
        Ok(())
    }

    async fn backup_plan(&self, _scope: &BackupScope) -> Result<BackupPlan, DriverError> {
        let mut conn = self.conn.lock().await;
        let (version, database, charset, collation) = server(&mut conn).await?;
        let product = match self.engine() {
            EngineKind::MariaDb => "MariaDB",
            _ => "MySQL",
        };

        let relations = relations(&mut conn).await?;
        let mut before_data = vec![BackupStatement::plain(format!(
            "ALTER DATABASE CHARACTER SET {charset} COLLATE {collation}"
        ))];
        before_data.extend(relations.before_data);

        let mut not_exported = relations.not_exported;
        let mut after_data = relations.after_data;
        let mut programs = Programs::default();
        programs.routines(&mut conn, &mut not_exported).await?;
        after_data.append(&mut programs.statements);
        after_data.extend(relations.views);
        programs.triggers(&mut conn).await?;
        programs.events(&mut conn).await?;
        after_data.append(&mut programs.statements);
        if programs.mode.is_some() {
            after_data.push(BackupStatement::plain(format!(
                "SET SQL_MODE = '{RESTORE_SQL_MODE}'"
            )));
        }
        not_exported.push(NotExported::new(
            "definers",
            "views, routines, triggers and events",
            "each belongs to the user who restores it",
        ));
        not_exported.push(NotExported::new(
            "privileges",
            "users and grants",
            "accounts belong to the server, not to the database",
        ));

        Ok(BackupPlan {
            server: format!("{product} {version}"),
            database,
            preamble: PREAMBLE.iter().map(|line| (*line).to_owned()).collect(),
            before_data,
            tables: relations.tables,
            after_data,
            closing: CLOSING.iter().map(|line| (*line).to_owned()).collect(),
            not_exported,
        })
    }

    async fn end_backup(&self) -> Result<(), DriverError> {
        self.conn
            .lock()
            .await
            .query_drop("ROLLBACK")
            .await
            .map_err(session_error)
    }
}

/// The version, the current database and its default character set and collation.
async fn server(conn: &mut Conn) -> Result<(String, String, String, String), DriverError> {
    let row: Option<Row> = conn
        .query_first("SELECT VERSION(), DATABASE(), @@character_set_database, @@collation_database")
        .await
        .map_err(session_error)?;
    let Some(mut row) = row else {
        return Err(no_database());
    };
    let database: Option<String> = take(&mut row, 1)?;
    let Some(database) = database else {
        return Err(no_database());
    };
    Ok((
        take(&mut row, 0)?,
        database,
        take(&mut row, 2)?,
        take(&mut row, 3)?,
    ))
}

fn no_database() -> DriverError {
    DriverError::Query {
        message: "no database is selected, so there is nothing to back up".into(),
        code: None,
    }
}

/// Tables with their rows, MariaDB sequences with their values, and each view as a stand-in and as its real
/// definition.
async fn relations(conn: &mut Conn) -> Result<Relations, DriverError> {
    let listed: Vec<Row> = conn.query(RELATIONS_SQL).await.map_err(session_error)?;
    let columns: Vec<Row> = conn.query(COLUMNS_SQL).await.map_err(session_error)?;
    let mut columns_of: HashMap<String, Vec<ColumnRow>> = HashMap::new();
    for mut row in columns {
        let table: String = take(&mut row, 0)?;
        columns_of.entry(table).or_default().push(ColumnRow {
            name: take(&mut row, 1)?,
            data_type: take(&mut row, 2)?,
            extra: take(&mut row, 3)?,
        });
    }

    let mut relations = Relations::default();
    for mut row in listed {
        let name: String = take(&mut row, 0)?;
        let kind: String = take(&mut row, 1)?;
        let columns = columns_of.remove(&name).unwrap_or_default();
        match kind.as_str() {
            "BASE TABLE" | "SYSTEM VERSIONED" => {
                let create = show_create(conn, "TABLE", &name, 1).await?;
                relations
                    .before_data
                    .extend(create.map(BackupStatement::plain));
                relations.tables.extend(script::table_rows(&name, &columns));
            }
            "VIEW" => {
                let Some(create) = show_create(conn, "VIEW", &name, 1).await? else {
                    relations.not_exported.push(hidden("view", &name));
                    continue;
                };
                relations
                    .before_data
                    .push(BackupStatement::plain(script::view_stand_in(
                        &name, &columns,
                    )));
                relations
                    .views
                    .push(BackupStatement::plain(script::view_definition(&create)));
            }
            "SEQUENCE" => sequence(conn, &name, &mut relations).await?,
            other => relations.not_exported.push(NotExported::new(
                &other.to_lowercase(),
                name,
                "this kind of table is not exported",
            )),
        }
    }
    Ok(relations)
}

/// A MariaDB sequence: its `CREATE` and, after the rows, the value it continues from.
async fn sequence(
    conn: &mut Conn,
    name: &str,
    relations: &mut Relations,
) -> Result<(), DriverError> {
    let Some(create) = show_create(conn, "SEQUENCE", name, 1).await? else {
        relations.not_exported.push(hidden("sequence", name));
        return Ok(());
    };
    let quoted = quote_identifier(name);
    let next: Option<i64> = conn
        .query_first(format!("SELECT next_not_cached_value FROM {quoted}"))
        .await
        .map_err(session_error)?;
    relations.before_data.push(BackupStatement::plain(create));
    if let Some(next) = next {
        relations.after_data.push(BackupStatement::plain(format!(
            "ALTER SEQUENCE {quoted} RESTART WITH {next}"
        )));
    }
    Ok(())
}

/// Routines, triggers and events as they are added to a plan. Each was created under an SQL mode that it
/// keeps for life, so the file sets that mode before creating it again.
#[derive(Default)]
struct Programs {
    statements: Vec<BackupStatement>,
    /// The mode the statements so far leave the session in; `None` while it is still the file's own.
    mode: Option<String>,
}

impl Programs {
    async fn routines(
        &mut self,
        conn: &mut Conn,
        not_exported: &mut Vec<NotExported>,
    ) -> Result<(), DriverError> {
        let routines: Vec<(String, String)> =
            conn.query(ROUTINES_SQL).await.map_err(session_error)?;
        for (name, kind) in routines {
            let keyword = if kind == "PROCEDURE" {
                "PROCEDURE"
            } else {
                "FUNCTION"
            };
            match show_create_program(conn, keyword, &name, 2).await? {
                Some((mode, create)) => self.push(&mode, &create),
                // Without SHOW_ROUTINE (or being its definer) the server hides the body.
                None => not_exported.push(hidden(&keyword.to_lowercase(), &name)),
            }
        }
        Ok(())
    }

    async fn triggers(&mut self, conn: &mut Conn) -> Result<(), DriverError> {
        let triggers: Vec<String> = conn.query(TRIGGERS_SQL).await.map_err(session_error)?;
        for name in triggers {
            if let Some((mode, create)) = show_create_program(conn, "TRIGGER", &name, 2).await? {
                self.push(&mode, &create);
            }
        }
        Ok(())
    }

    async fn events(&mut self, conn: &mut Conn) -> Result<(), DriverError> {
        let events: Vec<String> = conn.query(EVENTS_SQL).await.map_err(session_error)?;
        for name in events {
            if let Some((mode, create)) = show_create_program(conn, "EVENT", &name, 3).await? {
                self.push(&mode, &create);
            }
        }
        Ok(())
    }

    fn push(&mut self, mode: &str, create: &str) {
        if self.mode.as_deref() != Some(mode) {
            self.statements.push(BackupStatement::plain(format!(
                "SET SQL_MODE = {}",
                script::quote_text(mode)
            )));
            self.mode = Some(mode.to_owned());
        }
        let create = script::without_definer(create.trim_end().trim_end_matches(';'));
        self.statements.push(if create.contains(';') {
            BackupStatement::compound(create)
        } else {
            BackupStatement::plain(create)
        });
    }
}

/// Column `column` of `SHOW CREATE <keyword> <name>`: the statement, or `None` when the server hides it.
async fn show_create(
    conn: &mut Conn,
    keyword: &str,
    name: &str,
    column: usize,
) -> Result<Option<String>, DriverError> {
    let row: Option<Row> = conn
        .query_first(format!("SHOW CREATE {keyword} {}", quote_identifier(name)))
        .await
        .map_err(session_error)?;
    let Some(mut row) = row else {
        return Ok(None);
    };
    take(&mut row, column)
}

/// The SQL mode (column 1) and the statement (`column`) of a routine, trigger or event.
async fn show_create_program(
    conn: &mut Conn,
    keyword: &str,
    name: &str,
    column: usize,
) -> Result<Option<(String, String)>, DriverError> {
    let row: Option<Row> = conn
        .query_first(format!("SHOW CREATE {keyword} {}", quote_identifier(name)))
        .await
        .map_err(session_error)?;
    let Some(mut row) = row else {
        return Ok(None);
    };
    let mode: String = take(&mut row, 1)?;
    let create: Option<String> = take(&mut row, column)?;
    Ok(create.map(|create| (mode, create)))
}

fn hidden(kind: &str, name: &str) -> NotExported {
    NotExported::new(kind, name, "the server hides its definition from this user")
}

#[async_trait]
impl RestoreTarget for MySqlSession {
    async fn create_database(&self, name: &str) -> Result<(), DriverError> {
        self.conn
            .lock()
            .await
            .query_drop(format!("CREATE DATABASE {}", quote_identifier(name)))
            .await
            .map_err(session_error)
    }

    async fn relation_count(&self) -> Result<u64, DriverError> {
        let count: Option<u64> = self
            .conn
            .lock()
            .await
            .query_first(
                "SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE()",
            )
            .await
            .map_err(session_error)?;
        Ok(count.unwrap_or_default())
    }

    fn restores_atomically(&self) -> bool {
        false
    }

    /// A script from elsewhere may create a table before the one its foreign key points at.
    async fn begin_restore(&self) -> Result<(), DriverError> {
        self.conn
            .lock()
            .await
            .query_drop("SET FOREIGN_KEY_CHECKS = 0")
            .await
            .map_err(session_error)
    }

    async fn finish_restore(&self, _keep: bool) -> Result<(), DriverError> {
        self.conn
            .lock()
            .await
            .query_drop("SET FOREIGN_KEY_CHECKS = 1")
            .await
            .map_err(session_error)
    }
}
