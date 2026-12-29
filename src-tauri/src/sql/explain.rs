//! The statement that shows a query's plan, built by Oxbow and never taken from the agent. Pure text work.

use serde::Serialize;

use super::{StatementKind, classify_statement, split_statements, syntax};
use crate::dialects::engine_dialect;
use crate::domain::EngineKind;

/// Why a plan statement could not be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ExplainRefusal {
    #[error("send exactly one statement")]
    NotOneStatement,
    /// The statement already starts with `EXPLAIN`, which could carry `ANALYZE` and run the query.
    #[error("send the query without `EXPLAIN`: Oxbow adds it, and never runs the query")]
    AlreadyExplained,
    /// A plan with run times runs the statement, so only a statement that reads may ask for one.
    #[error("only a statement that reads can be explained with its run times")]
    AnalyzeNeedsRead,
    /// The engine has no plan with run times.
    #[error("this engine does not report run times in its plans")]
    AnalyzeUnsupported,
}

/// How the rows a plan statement returns are laid out, for the parser that reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanFormat {
    /// One JSON document (`EXPLAIN (FORMAT JSON)`).
    PostgresJson,
    /// One JSON document (`EXPLAIN FORMAT=JSON` in MySQL and MariaDB, `ANALYZE FORMAT=JSON` in MariaDB).
    MySqlJson,
    /// MySQL's indented tree (`EXPLAIN ANALYZE`), the only form its run times come in.
    MySqlTree,
    /// SQLite's `id`, `parent`, `notused`, `detail` rows.
    SqliteRows,
}

/// A statement that shows a plan, and how to read what it returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStatement {
    pub sql: String,
    pub format: PlanFormat,
}

/// How one engine shows a query's plan. Never `ANALYZE` unless asked for: it runs the statement.
pub trait PlanDialect: Sync {
    /// The statement that shows the plan of `statement` without running it.
    fn explain(&self, statement: &str) -> PlanStatement;
    /// The statement that runs `statement` and shows its plan with real rows and times; `None` when the
    /// engine has no such plan.
    fn analyze(&self, statement: &str) -> Option<PlanStatement>;
}

struct PostgresPlans;
struct MySqlPlans;
struct MariaDbPlans;
struct SqlitePlans;

impl PlanDialect for PostgresPlans {
    fn explain(&self, statement: &str) -> PlanStatement {
        PlanStatement {
            sql: format!("EXPLAIN (FORMAT JSON) {statement}"),
            format: PlanFormat::PostgresJson,
        }
    }

    fn analyze(&self, statement: &str) -> Option<PlanStatement> {
        Some(PlanStatement {
            sql: format!("EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {statement}"),
            format: PlanFormat::PostgresJson,
        })
    }
}

impl PlanDialect for MySqlPlans {
    fn explain(&self, statement: &str) -> PlanStatement {
        PlanStatement {
            sql: format!("EXPLAIN FORMAT=JSON {statement}"),
            format: PlanFormat::MySqlJson,
        }
    }

    /// MySQL's JSON plan has no run times; they only come with the tree form (8.0.18 and later).
    fn analyze(&self, statement: &str) -> Option<PlanStatement> {
        Some(PlanStatement {
            sql: format!("EXPLAIN ANALYZE {statement}"),
            format: PlanFormat::MySqlTree,
        })
    }
}

impl PlanDialect for MariaDbPlans {
    fn explain(&self, statement: &str) -> PlanStatement {
        MySqlPlans.explain(statement)
    }

    fn analyze(&self, statement: &str) -> Option<PlanStatement> {
        Some(PlanStatement {
            sql: format!("ANALYZE FORMAT=JSON {statement}"),
            format: PlanFormat::MySqlJson,
        })
    }
}

impl PlanDialect for SqlitePlans {
    /// SQLite's plan has no JSON form; its rows are the plan.
    fn explain(&self, statement: &str) -> PlanStatement {
        PlanStatement {
            sql: format!("EXPLAIN QUERY PLAN {statement}"),
            format: PlanFormat::SqliteRows,
        }
    }

    fn analyze(&self, _statement: &str) -> Option<PlanStatement> {
        None
    }
}

pub const POSTGRES_PLANS: &dyn PlanDialect = &PostgresPlans;
pub const MYSQL_PLANS: &dyn PlanDialect = &MySqlPlans;
pub const MARIADB_PLANS: &dyn PlanDialect = &MariaDbPlans;
pub const SQLITE_PLANS: &dyn PlanDialect = &SqlitePlans;

fn plans(engine: EngineKind) -> &'static dyn PlanDialect {
    engine_dialect(engine).plans
}

/// Why a plan with run times cannot be asked for `sql` on `engine`, if it cannot: the engine must have
/// one, and the statement must only read, since getting the times runs it.
pub fn analyze_refusal(engine: EngineKind, sql: &str) -> Option<ExplainRefusal> {
    if plans(engine).analyze(sql).is_none() {
        return Some(ExplainRefusal::AnalyzeUnsupported);
    }
    match classify_statement(engine, sql) {
        Ok(StatementKind::Read) => None,
        _ => Some(ExplainRefusal::AnalyzeNeedsRead),
    }
}

/// The statement that shows the plan of `sql`, which must be one statement that does not start with
/// `EXPLAIN`. With `analyze` the statement runs and the plan carries its real rows and times, so anything
/// but a read is refused ([`analyze_refusal`]); without it nothing runs.
pub fn plan_statement(
    engine: EngineKind,
    sql: &str,
    analyze: bool,
) -> Result<PlanStatement, ExplainRefusal> {
    let statement = single_unexplained(engine, sql)?;
    if !analyze {
        return Ok(plans(engine).explain(statement));
    }
    if let Some(refusal) = analyze_refusal(engine, statement) {
        return Err(refusal);
    }
    plans(engine)
        .analyze(statement)
        .ok_or(ExplainRefusal::AnalyzeUnsupported)
}

/// `EXPLAIN` around `sql`, which must be one statement. Never `ANALYZE`, which would run it: a statement
/// that already starts with `EXPLAIN` is refused rather than rewritten.
pub fn explain_statement(engine: EngineKind, sql: &str) -> Result<String, ExplainRefusal> {
    let statement = single_unexplained(engine, sql)?;
    Ok(plans(engine).explain(statement).sql)
}

/// The one statement of `sql`, refused when there are several or it already starts with `EXPLAIN`.
fn single_unexplained(engine: EngineKind, sql: &str) -> Result<&str, ExplainRefusal> {
    let spans = split_statements(engine, sql);
    let [span] = spans.as_slice() else {
        return Err(ExplainRefusal::NotOneStatement);
    };
    let statement = span.text(sql);
    let starts_with_explain = syntax(engine)
        .leading_word(statement)
        .is_some_and(|word| word.eq_ignore_ascii_case("explain"));
    if starts_with_explain {
        return Err(ExplainRefusal::AlreadyExplained);
    }
    Ok(statement)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postgres_asks_for_a_json_plan() {
        assert_eq!(
            explain_statement(EngineKind::Postgres, "select 1;").unwrap(),
            "EXPLAIN (FORMAT JSON) select 1"
        );
    }

    #[test]
    fn mysql_asks_for_a_json_plan() {
        assert_eq!(
            explain_statement(EngineKind::MySql, "SELECT * FROM t").unwrap(),
            "EXPLAIN FORMAT=JSON SELECT * FROM t"
        );
    }

    #[test]
    fn the_plan_statement_never_analyzes() {
        for engine in [EngineKind::Postgres, EngineKind::MySql] {
            let sql = explain_statement(engine, "SELECT 1").unwrap();
            assert!(!sql.to_ascii_lowercase().contains("analy"));
        }
    }

    #[test]
    fn an_explain_of_the_agent_is_refused_even_with_analyze() {
        for sql in [
            "EXPLAIN SELECT 1",
            "explain analyze select 1",
            "/* hi */ EXPLAIN (ANALYZE) SELECT 1",
        ] {
            assert_eq!(
                explain_statement(EngineKind::Postgres, sql),
                Err(ExplainRefusal::AlreadyExplained)
            );
        }
    }

    #[test]
    fn a_plan_with_run_times_uses_each_engines_own_statement() {
        let plan = |engine| plan_statement(engine, "SELECT 1", true).unwrap();
        assert_eq!(
            plan(EngineKind::Postgres),
            PlanStatement {
                sql: "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) SELECT 1".into(),
                format: PlanFormat::PostgresJson,
            }
        );
        assert_eq!(
            plan(EngineKind::MySql),
            PlanStatement {
                sql: "EXPLAIN ANALYZE SELECT 1".into(),
                format: PlanFormat::MySqlTree,
            }
        );
        assert_eq!(
            plan(EngineKind::MariaDb),
            PlanStatement {
                sql: "ANALYZE FORMAT=JSON SELECT 1".into(),
                format: PlanFormat::MySqlJson,
            }
        );
    }

    #[test]
    fn a_plan_with_run_times_is_refused_for_anything_but_a_read() {
        for sql in [
            "DELETE FROM orders",
            "UPDATE orders SET total = 0",
            "INSERT INTO orders VALUES (1)",
            "DROP TABLE orders",
            "WITH gone AS (DELETE FROM orders RETURNING *) SELECT * FROM gone",
            "CALL refresh()",
        ] {
            for engine in [EngineKind::Postgres, EngineKind::MySql, EngineKind::MariaDb] {
                assert_eq!(
                    plan_statement(engine, sql, true),
                    Err(ExplainRefusal::AnalyzeNeedsRead),
                    "{sql}"
                );
            }
        }
    }

    #[test]
    fn a_write_still_gets_a_plan_that_runs_nothing() {
        let plan = plan_statement(EngineKind::Postgres, "DELETE FROM orders", false).unwrap();
        assert_eq!(plan.sql, "EXPLAIN (FORMAT JSON) DELETE FROM orders");
    }

    #[test]
    fn sqlite_has_no_plan_with_run_times() {
        assert_eq!(
            plan_statement(EngineKind::Sqlite, "SELECT 1", true),
            Err(ExplainRefusal::AnalyzeUnsupported)
        );
        assert_eq!(
            plan_statement(EngineKind::Sqlite, "SELECT 1", false).unwrap(),
            PlanStatement {
                sql: "EXPLAIN QUERY PLAN SELECT 1".into(),
                format: PlanFormat::SqliteRows,
            }
        );
    }

    #[test]
    fn several_statements_are_refused() {
        assert_eq!(
            explain_statement(EngineKind::MySql, "select 1; select 2"),
            Err(ExplainRefusal::NotOneStatement)
        );
    }

    #[test]
    fn nothing_is_refused_as_not_one_statement() {
        assert_eq!(
            explain_statement(EngineKind::Postgres, "  "),
            Err(ExplainRefusal::NotOneStatement)
        );
    }
}
