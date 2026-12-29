//! Plans of real statements on every engine, through the session service as the Plan tab asks for them:
//! PostgreSQL on `localhost:54329`, MySQL on `localhost:33069` (MariaDB on `33079` with
//! `OXBOW_MYSQL_TARGET=mariadb`) and a SQLite file. Run with the servers up:
//!
//! `cargo test --all-features --test plan_explain -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use std::sync::Arc;

use oxbow_lib::connections::{ConnectionService, ConnectionStore};
use oxbow_lib::domain::{ColumnMeta, ConnectionConfig, DriverError, EngineKind, Row, TlsMode};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{BatchSink, DriverRegistry, SinkFlow};
use oxbow_lib::plan::{
    AnalyzeSupport, ExplainError, PlanFlag, PlanNode, QueryPlan, SuggestionReason, explain,
};
use oxbow_lib::secrets::{InMemorySecretStore, SecretStore};
use oxbow_lib::sessions::SessionServices;
use oxbow_lib::sql::ExplainRefusal;

const JOIN: &str = "SELECT c.name, o.total FROM plan_it_orders o \
                    JOIN plan_it_customers c ON c.id = o.customer_id \
                    WHERE o.status = 'refunded' ORDER BY o.total DESC";
const ORDERS: u64 = 20_000;

/// Counts the rows of a statement and keeps the first cell, for the checks that nothing was deleted.
#[derive(Default)]
struct FirstCell(std::sync::Mutex<Option<oxbow_lib::domain::Cell>>);

impl BatchSink for FirstCell {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        let first = rows
            .into_iter()
            .next()
            .and_then(|row| row.into_iter().next());
        let mut kept = self.0.lock().unwrap();
        if kept.is_none() {
            *kept = first;
        }
        Ok(SinkFlow::Continue)
    }
}

/// A session service with one open session on `config`.
struct Fixture {
    _dir: tempfile::TempDir,
    sessions: SessionServices,
    session_id: String,
    schema: &'static str,
}

impl Fixture {
    async fn open(config: ConnectionConfig, password: Option<&str>, schema: &'static str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let connections = Arc::new(ConnectionStore::new(dir.path().join("connections.json")));
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        let id = config.id.clone();
        ConnectionService::new(&connections, &*secrets)
            .save_connection(config, password, None)
            .unwrap();
        let mut registry = DriverRegistry::default();
        registry.register(Arc::new(PostgresConnector::new()));
        registry.register(Arc::new(mysql_target::connector()));
        registry.register(Arc::new(SqliteConnector::new()));
        let sessions = SessionServices::builder(Arc::new(registry), connections, secrets).build();
        let session_id = sessions.pool.open(&id).await.unwrap();
        Self {
            _dir: dir,
            sessions,
            session_id,
            schema,
        }
    }

    async fn run(&self, sql: &str) {
        self.sessions
            .runner
            .run_unbuffered(&self.session_id, sql, &FirstCell::default())
            .await
            .unwrap_or_else(|error| panic!("{sql} failed: {error}"));
    }

    async fn count(&self, table: &str) -> oxbow_lib::domain::Cell {
        let sink = FirstCell::default();
        self.sessions
            .runner
            .run_unbuffered(
                &self.session_id,
                &format!("SELECT count(*) FROM {table}"),
                &sink,
            )
            .await
            .unwrap();
        sink.0.into_inner().unwrap().unwrap()
    }

    /// Two tables: 2,000 customers and 20,000 orders, one in fifty refunded, with no index on the
    /// orders' `status` or `customer_id`.
    async fn seed(&self, analyze: &[&str]) {
        let digits = (0..10)
            .map(|digit| format!("SELECT {digit} AS n"))
            .collect::<Vec<_>>()
            .join(" UNION ALL ");
        let numbers = format!(
            "SELECT a.n + b.n * 10 + c.n * 100 + d.n * 1000 + e.n * 10000 + 1 AS id \
             FROM ({digits}) a, ({digits}) b, ({digits}) c, ({digits}) d, \
             (SELECT 0 AS n UNION ALL SELECT 1) e"
        );
        for sql in [
            "DROP TABLE IF EXISTS plan_it_orders".to_owned(),
            "DROP TABLE IF EXISTS plan_it_customers".to_owned(),
            "CREATE TABLE plan_it_customers (id integer PRIMARY KEY, name varchar(60) NOT NULL)"
                .to_owned(),
            "CREATE TABLE plan_it_orders (id integer PRIMARY KEY, customer_id integer NOT NULL, \
             status varchar(20) NOT NULL, total integer NOT NULL)"
                .to_owned(),
            format!(
                "INSERT INTO plan_it_customers SELECT g.id, 'customer' FROM ({numbers}) g \
                 WHERE g.id <= 2000"
            ),
            format!(
                "INSERT INTO plan_it_orders SELECT g.id, 1 + g.id % 2000, \
                 CASE WHEN g.id % 50 = 0 THEN 'refunded' ELSE 'paid' END, g.id % 500 \
                 FROM ({numbers}) g"
            ),
        ] {
            self.run(&sql).await;
        }
        for sql in analyze {
            self.run(sql).await;
        }
    }

    async fn plan(&self, sql: &str, analyze: bool) -> Result<QueryPlan, ExplainError> {
        explain(
            &self.sessions.pool,
            &self.sessions.runner,
            &self.sessions.catalog,
            &self.session_id,
            sql,
            analyze,
            Some(self.schema),
        )
        .await
    }

    async fn drop_tables(&self) {
        self.run("DROP TABLE IF EXISTS plan_it_orders").await;
        self.run("DROP TABLE IF EXISTS plan_it_customers").await;
    }
}

fn server(id: &str, engine: EngineKind, port: u16) -> ConnectionConfig {
    ConnectionConfig {
        id: id.into(),
        name: format!("Integration {id}"),
        engine,
        host: "localhost".into(),
        port,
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

fn steps(node: &PlanNode) -> Vec<&PlanNode> {
    let mut all = vec![node];
    for child in &node.children {
        all.extend(steps(child));
    }
    all
}

/// The step that reads `plan_it_orders`.
fn orders_step(plan: &QueryPlan) -> &PlanNode {
    let root = plan.root.as_ref().expect("the plan has a tree");
    steps(root)
        .into_iter()
        .find(|node| node.table.as_deref() == Some("plan_it_orders"))
        .unwrap_or_else(|| panic!("no step on plan_it_orders: {root:#?}"))
}

fn is_large_full_scan(node: &PlanNode) -> bool {
    node.flags
        .iter()
        .any(|flag| matches!(flag, PlanFlag::FullScan { table_rows } if *table_rows > 10_000.0))
}

/// What every server engine must show for the join: the full scan of the large table, flagged, and an
/// index on the filtered column suggested but never created.
async fn check_estimated_join(fx: &Fixture) -> QueryPlan {
    let plan = fx.plan(JOIN, false).await.unwrap();
    assert!(!plan.analyzed);
    assert_eq!(plan.analyze, AnalyzeSupport::Available);
    assert!(plan.total_cost.is_some_and(|cost| cost > 0.0), "{plan:#?}");
    assert!(!plan.raw.is_empty());

    let root = plan.root.as_ref().unwrap();
    let shares: f64 = steps(root).iter().filter_map(|node| node.share).sum();
    assert!((shares - 1.0).abs() < 1e-6, "shares add up to 1: {shares}");
    let most_expensive = steps(root)
        .iter()
        .filter(|node| node.flags.contains(&PlanFlag::MostExpensive))
        .count();
    assert_eq!(most_expensive, 1);

    let scan = orders_step(&plan);
    assert!(is_large_full_scan(scan), "{scan:#?}");
    assert!(scan.estimated_rows.is_some());
    assert_eq!(scan.actual_rows, None);

    let [suggestion] = plan.suggestions.as_slice() else {
        panic!("one suggestion: {:#?}", plan.suggestions);
    };
    assert_eq!(suggestion.table, "plan_it_orders");
    assert_eq!(suggestion.columns, ["status"]);
    assert_eq!(suggestion.reason, SuggestionReason::Filter);
    assert_eq!(suggestion.node_id, scan.id);
    assert!(suggestion.statement.contains("INDEX"), "{suggestion:?}");
    plan
}

/// A plan with run times is refused for a write, which does not run; its plain plan runs nothing either.
async fn check_writes_never_run(fx: &Fixture) {
    let delete = "DELETE FROM plan_it_orders WHERE status = 'refunded'";
    let refused = fx.plan(delete, true).await;
    assert!(
        matches!(
            refused,
            Err(ExplainError::Refused(ExplainRefusal::AnalyzeNeedsRead))
        ),
        "{refused:?}"
    );
    let plan = fx.plan(delete, false).await.unwrap();
    assert_eq!(plan.analyze, AnalyzeSupport::NotARead);
    assert!(plan.root.is_some());
    assert_eq!(
        fx.count("plan_it_orders").await,
        oxbow_lib::domain::Cell::Int(i64::try_from(ORDERS).unwrap())
    );

    let already = fx.plan("EXPLAIN SELECT 1", false).await;
    assert!(
        matches!(
            already,
            Err(ExplainError::Refused(ExplainRefusal::AlreadyExplained))
        ),
        "{already:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_plans_flag_the_full_scan_and_carry_run_times_when_analyzed() {
    let config = server("it-plan-pg", EngineKind::Postgres, 54329);
    let fx = Fixture::open(config, Some("oxbow"), "public").await;
    fx.seed(&["ANALYZE plan_it_customers", "ANALYZE plan_it_orders"])
        .await;

    let estimated = check_estimated_join(&fx).await;
    let scan = orders_step(&estimated);
    assert_eq!(scan.operation, "Seq Scan");
    assert_eq!(scan.alias.as_deref(), Some("o"));
    assert!(
        estimated.suggestions[0]
            .statement
            .starts_with("CREATE INDEX")
    );

    let analyzed = fx.plan(JOIN, true).await.unwrap();
    assert!(analyzed.analyzed);
    assert!(analyzed.execution_ms.is_some());
    assert!(analyzed.planning_ms.is_some());
    let scan = orders_step(&analyzed);
    assert_eq!(scan.actual_rows, Some(400.0));
    assert_eq!(scan.loops, Some(1.0));
    assert!(scan.actual_ms.is_some());
    let root = analyzed.root.as_ref().unwrap();
    assert_eq!(root.actual_rows, Some(400.0));

    check_writes_never_run(&fx).await;
    fx.drop_tables().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MySQL on localhost:33069, or MariaDB on localhost:33079 with OXBOW_MYSQL_TARGET=mariadb"]
async fn mysql_plans_flag_the_full_scan_and_carry_run_times_when_analyzed() {
    let config = server("it-plan-my", mysql_target::engine(), mysql_target::port());
    let fx = Fixture::open(config, Some("oxbow"), "oxbow").await;
    fx.seed(&["ANALYZE TABLE plan_it_customers, plan_it_orders"])
        .await;

    let estimated = check_estimated_join(&fx).await;
    let scan = orders_step(&estimated);
    // The servers print the alias; the table behind it is read from the statement.
    assert_eq!(scan.alias.as_deref(), Some("o"));
    assert_eq!(scan.operation, "Full Table Scan");
    assert!(
        estimated.suggestions[0]
            .statement
            .contains("`plan_it_orders`")
    );

    let analyzed = fx.plan(JOIN, true).await.unwrap();
    assert!(analyzed.analyzed);
    assert!(analyzed.execution_ms.is_some(), "{analyzed:#?}");
    let root = analyzed.root.as_ref().unwrap();
    let timed = steps(root)
        .iter()
        .filter(|node| node.actual_ms.is_some())
        .count();
    assert!(timed > 0, "{root:#?}");
    let scan = orders_step(&analyzed);
    assert!(is_large_full_scan(scan), "{scan:#?}");
    assert!(scan.actual_rows.is_some());
    assert_eq!(analyzed.suggestions.len(), 1, "{:#?}", analyzed.suggestions);

    check_writes_never_run(&fx).await;
    fx.drop_tables().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sqlite_plans_show_their_steps_and_have_no_run_times() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let config = ConnectionConfig {
        host: String::new(),
        port: 0,
        user: String::new(),
        database: Some(file.path().to_string_lossy().into_owned()),
        tls: TlsMode::Disable,
        ..server("it-plan-sqlite", EngineKind::Sqlite, 0)
    };
    let fx = Fixture::open(config, None, "main").await;
    fx.seed(&[]).await;

    let plan = fx.plan(JOIN, false).await.unwrap();
    assert_eq!(plan.analyze, AnalyzeSupport::Unsupported);
    assert_eq!(plan.total_cost, None);
    assert!(plan.raw.starts_with("QUERY PLAN\n"), "{}", plan.raw);
    let root = plan.root.as_ref().unwrap();
    let all = steps(root);
    assert!(
        all.iter()
            .all(|node| node.share.is_none() && node.cost.is_none())
    );
    let scan = all
        .iter()
        .find(|node| node.operation == "Scan")
        .unwrap_or_else(|| panic!("a scan: {root:#?}"));
    assert_eq!(scan.table.as_deref(), Some("o"));
    let search = all
        .iter()
        .find(|node| node.operation == "Search")
        .unwrap_or_else(|| panic!("a search: {root:#?}"));
    assert_eq!(search.table.as_deref(), Some("c"));
    assert!(search.index.is_some());
    // SQLite has no table sizes, so nothing is flagged or suggested.
    assert!(plan.suggestions.is_empty());

    let refused = fx.plan(JOIN, true).await;
    assert!(
        matches!(
            refused,
            Err(ExplainError::Refused(ExplainRefusal::AnalyzeUnsupported))
        ),
        "{refused:?}"
    );
}
