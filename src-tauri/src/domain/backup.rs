//! What a driver hands the backup service: the SQL that recreates a database, in the order it must run, and
//! how to read each table's rows. Engine-neutral: every string here is finished SQL in the engine's own
//! dialect, so the service only writes it down.

use serde::Serialize;

/// What a backup covers inside the database the session is connected to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BackupScope {
    /// One schema of the database (PostgreSQL), or `None` for all of it. Engines without schemas inside a
    /// database ignore it.
    pub schema: Option<String>,
}

/// Everything a backup file holds besides the rows, and where the rows come from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BackupPlan {
    /// The server as it names itself (`PostgreSQL 17.2`), for the file's header.
    pub server: String,
    /// The database the plan was read from.
    pub database: String,
    /// Session settings the rest of the file relies on, first in the file.
    pub preamble: Vec<String>,
    /// What must exist before the rows go in: schemas, types, sequences, tables.
    pub before_data: Vec<BackupStatement>,
    /// The tables whose rows are written, in the order they are read.
    pub tables: Vec<BackupTable>,
    /// What is faster or only possible once the rows are in: sequence values, indexes, foreign keys, views,
    /// triggers.
    pub after_data: Vec<BackupStatement>,
    /// Statements that undo the preamble, last in the file.
    pub closing: Vec<String>,
    /// Objects the database holds that the file does not recreate.
    pub not_exported: Vec<NotExported>,
}

/// One statement of a backup, without its terminator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupStatement {
    pub sql: String,
    /// The statement has `;` inside its body (a MySQL routine or trigger), so the file wraps it in a
    /// `DELIMITER` section for the engine's command-line client.
    pub compound: bool,
}

impl BackupStatement {
    pub fn plain(sql: impl Into<String>) -> Self {
        Self {
            sql: sql.into(),
            compound: false,
        }
    }

    pub fn compound(sql: impl Into<String>) -> Self {
        Self {
            sql: sql.into(),
            compound: true,
        }
    }
}

/// One table's rows: how to read them and how to write them back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupTable {
    /// The name people know it by (`public.orders`), for progress and the summary.
    pub name: String,
    /// A `SELECT` that returns every row with each value already written as an SQL literal of the engine
    /// (`'O''Brien'`, `NULL`, `X'00ff'`), one text column per table column. The server does the quoting, so
    /// no value passes through a type Oxbow would have to map back.
    pub select: String,
    /// `INSERT INTO <table> (<columns>) VALUES`, to be followed by the rows.
    pub insert: String,
}

/// An object the backup leaves out, said in the file and in the summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotExported {
    /// `policy`, `aggregate`, `virtual table`.
    pub kind: String,
    pub name: String,
    /// Why, in a short sentence without a period.
    pub reason: String,
}

impl NotExported {
    pub fn new(kind: &str, name: impl Into<String>, reason: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            name: name.into(),
            reason: reason.to_owned(),
        }
    }
}
