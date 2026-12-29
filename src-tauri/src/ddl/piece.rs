use std::collections::HashSet;

use super::builder::DdlStatement;

/// A piece of DDL before it becomes a statement: a statement of its own, or one clause of an `ALTER TABLE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ddl {
    Statement(String),
    Clause(AlterClause),
}

/// `clause` of `ALTER TABLE table_sql …`, with the columns and keys it touches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AlterClause {
    table_sql: String,
    clause: String,
    touches: Vec<Touched>,
}

/// A column or a key (index, foreign key, constraint) a clause creates, renames, changes or drops. Names are
/// lower-cased: MySQL compares them without case, and a false match only costs an extra statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Touched {
    Column(String),
    Key(String),
}

impl Touched {
    pub(super) fn column(name: &str) -> Self {
        Self::Column(name.to_lowercase())
    }

    pub(super) fn key(name: &str) -> Self {
        Self::Key(name.to_lowercase())
    }
}

impl Ddl {
    pub(super) fn clause(table_sql: &str, clause: String, touches: Vec<Touched>) -> Self {
        Self::Clause(AlterClause {
            table_sql: table_sql.to_owned(),
            clause,
            touches,
        })
    }
}

/// The statements of `pieces` (each with the index of its change), in order.
///
/// With `join`, consecutive clauses on the same table become one `ALTER TABLE`, which MySQL applies whole or
/// not at all; this is how an engine that commits each statement keeps a table's changes together. A clause
/// that touches a column or key an earlier clause of the statement touched starts a new one, since MySQL
/// resolves every clause against the table as it was (`RENAME COLUMN a TO b, MODIFY COLUMN b` fails).
/// Without `join`, every clause is its own statement.
pub(super) fn statements(pieces: Vec<(usize, Ddl)>, join: bool) -> Vec<DdlStatement> {
    let mut statements = Vec::new();
    let mut open: Option<OpenAlter> = None;
    for (change, piece) in pieces {
        match piece {
            Ddl::Statement(sql) => {
                statements.extend(open.take().map(OpenAlter::finish));
                statements.push(DdlStatement {
                    change,
                    last_change: change,
                    sql,
                });
            }
            Ddl::Clause(clause) => {
                if let Some(alter) = open.as_mut().filter(|alter| join && alter.takes(&clause)) {
                    alter.push(change, clause);
                    continue;
                }
                statements.extend(open.take().map(OpenAlter::finish));
                open = Some(OpenAlter::new(change, clause));
            }
        }
    }
    statements.extend(open.map(OpenAlter::finish));
    statements
}

/// An `ALTER TABLE` still taking clauses.
struct OpenAlter {
    first_change: usize,
    last_change: usize,
    table_sql: String,
    clauses: Vec<String>,
    touched: HashSet<Touched>,
}

impl OpenAlter {
    fn new(change: usize, clause: AlterClause) -> Self {
        Self {
            first_change: change,
            last_change: change,
            table_sql: clause.table_sql,
            clauses: vec![clause.clause],
            touched: clause.touches.into_iter().collect(),
        }
    }

    fn takes(&self, clause: &AlterClause) -> bool {
        clause.table_sql == self.table_sql
            && clause
                .touches
                .iter()
                .all(|touched| !self.touched.contains(touched))
    }

    fn push(&mut self, change: usize, clause: AlterClause) {
        self.last_change = change;
        self.clauses.push(clause.clause);
        self.touched.extend(clause.touches);
    }

    fn finish(self) -> DdlStatement {
        DdlStatement {
            change: self.first_change,
            last_change: self.last_change,
            sql: format!("ALTER TABLE {} {}", self.table_sql, self.clauses.join(", ")),
        }
    }
}
