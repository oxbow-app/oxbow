//! `table_structure` against a real MySQL on `localhost:33069` (user, password and database `oxbow`). The
//! fixture tables (`structure_it_*`) have a composite primary key, foreign keys with actions in both
//! directions, unique, descending, functional and prefix indexes, a check constraint, triggers,
//! auto-increment and generated columns, comments and a view. With binary logging on, only a `SUPER` user may
//! create triggers, so the triggers are created as `root` (password `oxbow`, from `docker-compose.yml`). Run
//! with the server up:
//!
//! `cargo test --all-features --test mysql_structure -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use oxbow_lib::domain::{
    ColumnIdentity, ConnectionConfig, DriverError, EngineKind, GeneratedColumn, ReferentialAction,
    TableKind, TableStructure, TlsMode, TriggerEvent, TriggerTiming,
};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::sql::split_statements;
use tokio::sync::OnceCell;

const PASSWORD: &str = "oxbow";
const SCHEMA: &str = "oxbow";

const FIXTURE_SQL: &str = r"
DROP VIEW IF EXISTS structure_it_open_orders;
DROP TABLE IF EXISTS structure_it_order_lines;
DROP TABLE IF EXISTS structure_it_orders;
DROP TABLE IF EXISTS structure_it_tenants;
CREATE TABLE structure_it_tenants (
  id int NOT NULL AUTO_INCREMENT PRIMARY KEY,
  name varchar(80) NOT NULL,
  KEY tenants_name_prefix_idx (name(10))
) COMMENT = 'Tenants';
CREATE TABLE structure_it_orders (
  tenant_id int NOT NULL,
  id bigint NOT NULL,
  code varchar(40) NOT NULL DEFAULT 'new',
  price decimal(10,2) NOT NULL COMMENT 'Unit price',
  quantity int NOT NULL DEFAULT 1,
  total decimal(12,2) GENERATED ALWAYS AS (price * quantity) STORED,
  label varchar(90) AS (concat(code, ' x')) VIRTUAL,
  status varchar(20),
  created_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (tenant_id, id),
  UNIQUE KEY orders_code_unique (tenant_id, code),
  KEY orders_created_idx (created_at DESC),
  KEY orders_lower_idx ((lower(status))),
  CONSTRAINT structure_it_quantity_positive CHECK (quantity > 0),
  CONSTRAINT structure_it_orders_tenant_fk FOREIGN KEY (tenant_id) REFERENCES structure_it_tenants (id)
    ON UPDATE CASCADE ON DELETE CASCADE
) COMMENT = 'Customer''s orders';
CREATE TABLE structure_it_order_lines (
  tenant_id int,
  order_id bigint,
  line int NOT NULL PRIMARY KEY,
  CONSTRAINT structure_it_order_lines_order_fk FOREIGN KEY (tenant_id, order_id)
    REFERENCES structure_it_orders (tenant_id, id) ON DELETE SET NULL
);
CREATE VIEW structure_it_open_orders AS
  SELECT tenant_id, id, code FROM structure_it_orders WHERE status = 'open';
";

const TRIGGERS_SQL: &str = r"
CREATE TRIGGER structure_it_orders_touch BEFORE INSERT ON structure_it_orders
  FOR EACH ROW SET NEW.status = COALESCE(NEW.status, 'open');
DELIMITER ;;
CREATE TRIGGER structure_it_orders_audit AFTER DELETE ON structure_it_orders FOR EACH ROW
BEGIN
  SET @deleted = OLD.id;
  SET @deleted_tenant = OLD.tenant_id;
END;;
DELIMITER ;
";

fn config(user: &str) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-structure".into(),
        name: "Integration structure".into(),
        engine: mysql_target::engine(),
        host: "localhost".into(),
        port: mysql_target::port(),
        user: user.into(),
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

async fn connect(user: &str) -> Box<dyn Session> {
    mysql_target::connector()
        .connect(&config(user), Some(PASSWORD))
        .await
        .expect("the integration database is reachable")
}

async fn run_script(session: &dyn Session, script: &str) {
    for span in split_statements(EngineKind::MySql, script) {
        let sql = span.text(script);
        session
            .execute(sql, &[], &RecordingSink::default())
            .await
            .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    }
}

/// The functional index of `structure_it_orders`.
const FUNCTIONAL_INDEX: &str = "  KEY orders_lower_idx ((lower(status))),\n";

/// `FIXTURE_SQL` for the target: MariaDB has no functional indexes, so there the table goes without one.
fn fixture_sql() -> String {
    if mysql_target::is_mariadb() {
        return FIXTURE_SQL.replace(FUNCTIONAL_INDEX, "");
    }
    FIXTURE_SQL.to_owned()
}

/// Creates the fixture once for every test in this file.
async fn fixture() -> Box<dyn Session> {
    static CREATED: OnceCell<()> = OnceCell::const_new();
    let session = connect("oxbow").await;
    CREATED
        .get_or_init(|| async {
            run_script(session.as_ref(), &fixture_sql()).await;
            run_script(connect("root").await.as_ref(), TRIGGERS_SQL).await;
        })
        .await;
    session
}

async fn structure(table: &str) -> TableStructure {
    let session = fixture().await;
    session
        .table_structure(SCHEMA, table)
        .await
        .unwrap_or_else(|error| panic!("{table} structure failed: {error:?}"))
}

/// How the server writes `CURRENT_TIMESTAMP` in a default or `ON UPDATE`.
fn current_timestamp() -> &'static str {
    mysql_target::pick("CURRENT_TIMESTAMP", "current_timestamp()")
}

fn names<'a>(items: impl IntoIterator<Item = &'a String>) -> Vec<&'a str> {
    items.into_iter().map(String::as_str).collect()
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn columns_report_full_types_nullability_and_defaults() {
    let orders = structure("structure_it_orders").await;

    let types: Vec<String> = orders
        .columns
        .iter()
        .map(|column| mysql_target::declared(&column.data_type))
        .collect();
    let summary: Vec<_> = orders
        .columns
        .iter()
        .zip(&types)
        .map(|(column, data_type)| {
            (
                column.name.as_str(),
                data_type.as_str(),
                column.nullable,
                column.default.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("tenant_id", "int", false, None),
            ("id", "bigint", false, None),
            ("code", "varchar(40)", false, Some("'new'")),
            ("price", "decimal(10,2)", false, None),
            ("quantity", "int", false, Some("1")),
            ("total", "decimal(12,2)", true, None),
            ("label", "varchar(90)", true, None),
            ("status", "varchar(20)", true, None),
            ("created_at", "timestamp", false, Some(current_timestamp())),
        ]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn columns_report_auto_increment_generation_comments_and_key_membership() {
    let orders = structure("structure_it_orders").await;
    let column = |name: &str| {
        orders
            .columns
            .iter()
            .find(|column| column.name == name)
            .unwrap_or_else(|| panic!("no column {name}"))
    };

    assert_eq!(
        column("created_at").on_update.as_deref(),
        Some(current_timestamp())
    );
    assert_eq!(column("status").on_update, None);
    // Each server prints the expression its own way: MySQL in parentheses and with the literal's
    // character set, MariaDB as written.
    assert_eq!(
        column("total").generated,
        Some(GeneratedColumn {
            expression: mysql_target::pick("(`price` * `quantity`)", "`price` * `quantity`").into(),
            stored: true,
        })
    );
    let label = column("label")
        .generated
        .clone()
        .expect("label is generated");
    assert!(!label.stored);
    let label_start = mysql_target::pick("concat(`code`,_", "concat(`code`,' x')");
    assert!(
        label.expression.starts_with(label_start) && label.expression.ends_with("' x')"),
        "{}",
        label.expression
    );
    assert_eq!(column("price").comment.as_deref(), Some("Unit price"));
    let keyed: Vec<_> = orders
        .columns
        .iter()
        .filter(|column| column.is_primary_key)
        .map(|column| column.name.as_str())
        .collect();
    assert_eq!(keyed, ["tenant_id", "id"]);
    assert_eq!(orders.comment.as_deref(), Some("Customer's orders"));
    let tenants = structure("structure_it_tenants").await;
    assert_eq!(
        tenants.columns[0].identity,
        Some(ColumnIdentity::AutoIncrement)
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_composite_primary_key_keeps_key_order() {
    let orders = structure("structure_it_orders").await;

    let key = orders.primary_key.expect("orders has a primary key");
    assert_eq!(key.name, "PRIMARY");
    assert_eq!(key.columns, ["tenant_id", "id"]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn indexes_report_columns_method_and_uniqueness() {
    let orders = structure("structure_it_orders").await;

    let summary: Vec<_> = orders
        .indexes
        .iter()
        .map(|index| {
            (
                index.name.as_str(),
                names(&index.columns),
                index.unique,
                index.primary,
                index.method.as_str(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                "orders_code_unique",
                vec!["tenant_id", "code"],
                true,
                false,
                "BTREE"
            ),
            (
                "orders_created_idx",
                vec!["created_at DESC"],
                false,
                false,
                "BTREE"
            ),
            (
                "orders_lower_idx",
                vec!["lower(`status`)"],
                false,
                false,
                "BTREE"
            ),
            ("PRIMARY", vec!["tenant_id", "id"], true, true, "BTREE"),
        ]
        .into_iter()
        // MariaDB has no functional indexes: its fixture has no `orders_lower_idx`.
        .filter(|index| !(mysql_target::is_mariadb() && index.0 == "orders_lower_idx"))
        .collect::<Vec<_>>()
    );
    assert!(orders.indexes.iter().all(|index| index.predicate.is_none()));
    let tenants = structure("structure_it_tenants").await;
    let prefix = tenants
        .indexes
        .iter()
        .find(|index| index.name == "tenants_name_prefix_idx")
        .expect("the prefix index is listed");
    assert_eq!(prefix.columns, ["name(10)"]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn foreign_keys_report_columns_target_and_actions() {
    let orders = structure("structure_it_orders").await;

    let [key] = orders.foreign_keys.as_slice() else {
        panic!("orders has one foreign key: {:?}", orders.foreign_keys);
    };
    assert_eq!(key.name, "structure_it_orders_tenant_fk");
    assert_eq!(
        (key.schema.as_str(), key.table.as_str()),
        (SCHEMA, "structure_it_orders")
    );
    assert_eq!(key.columns, ["tenant_id"]);
    assert_eq!(
        (
            key.referenced_schema.as_str(),
            key.referenced_table.as_str()
        ),
        (SCHEMA, "structure_it_tenants")
    );
    assert_eq!(key.referenced_columns, ["id"]);
    assert_eq!(key.on_update, ReferentialAction::Cascade);
    assert_eq!(key.on_delete, ReferentialAction::Cascade);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn referenced_by_lists_incoming_composite_keys() {
    let orders = structure("structure_it_orders").await;

    let [key] = orders.referenced_by.as_slice() else {
        panic!("one table references orders: {:?}", orders.referenced_by);
    };
    assert_eq!(key.name, "structure_it_order_lines_order_fk");
    assert_eq!(key.table, "structure_it_order_lines");
    assert_eq!(key.columns, ["tenant_id", "order_id"]);
    assert_eq!(key.referenced_table, "structure_it_orders");
    assert_eq!(key.referenced_columns, ["tenant_id", "id"]);
    // Without `ON UPDATE`, MySQL reports `NO ACTION` and MariaDB `RESTRICT` (the same thing in InnoDB).
    assert_eq!(
        key.on_update,
        mysql_target::pick(ReferentialAction::NoAction, ReferentialAction::Restrict)
    );
    assert_eq!(key.on_delete, ReferentialAction::SetNull);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn check_and_unique_constraints_are_listed() {
    let orders = structure("structure_it_orders").await;

    let checks: Vec<_> = orders
        .checks
        .iter()
        .map(|check| (check.name.as_str(), check.expression.as_str()))
        .collect();
    assert_eq!(
        checks,
        // MySQL wraps the expression in parentheses, MariaDB keeps it as written.
        [(
            "structure_it_quantity_positive",
            mysql_target::pick("(`quantity` > 0)", "`quantity` > 0")
        )]
    );
    let uniques: Vec<_> = orders
        .uniques
        .iter()
        .map(|unique| (unique.name.as_str(), names(&unique.columns)))
        .collect();
    assert_eq!(uniques, [("orders_code_unique", vec!["tenant_id", "code"])]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn triggers_report_timing_events_and_definition() {
    let orders = structure("structure_it_orders").await;

    let summary: Vec<_> = orders
        .triggers
        .iter()
        .map(|trigger| {
            (
                trigger.name.as_str(),
                trigger.timing,
                trigger.events.clone(),
                trigger.for_each_row,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                "structure_it_orders_audit",
                TriggerTiming::After,
                vec![TriggerEvent::Delete],
                true
            ),
            (
                "structure_it_orders_touch",
                TriggerTiming::Before,
                vec![TriggerEvent::Insert],
                true
            ),
        ]
    );
    assert_eq!(
        orders.triggers[1].definition,
        "CREATE TRIGGER `structure_it_orders_touch` BEFORE INSERT ON `structure_it_orders` \
         FOR EACH ROW SET NEW.status = COALESCE(NEW.status, 'open')"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_ddl_is_show_create_table_plus_the_triggers() {
    let orders = structure("structure_it_orders").await;

    assert!(
        mysql_target::declared(&orders.ddl)
            .starts_with("CREATE TABLE `structure_it_orders` (\n  `tenant_id` int NOT NULL,"),
        "{}",
        orders.ddl
    );
    assert!(orders.ddl.contains("PRIMARY KEY (`tenant_id`,`id`)"));
    assert!(orders.ddl.contains("COMMENT='Customer''s orders';"));
    assert!(
        orders
            .ddl
            .contains("DELIMITER ;;\nCREATE TRIGGER `structure_it_orders_audit` AFTER DELETE")
    );
    let statements = split_statements(EngineKind::MySql, &orders.ddl);
    assert_eq!(statements.len(), 3, "table and two triggers");
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_view_reports_its_definition_and_create_statement() {
    let view = structure("structure_it_open_orders").await;

    assert_eq!(view.kind, TableKind::View);
    assert_eq!(view.comment, None);
    let definition = view.view_definition.expect("a view has a definition");
    assert!(definition.starts_with("select "), "{definition}");
    assert!(
        definition.contains("`structure_it_orders`.`status` = 'open'"),
        "{definition}"
    );
    assert!(view.ddl.starts_with("CREATE ALGORITHM="), "{}", view.ddl);
    assert!(
        view.ddl
            .contains("VIEW `structure_it_open_orders` AS select"),
        "{}",
        view.ddl
    );
    assert_eq!(view.columns.len(), 3);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_missing_table_is_a_no_such_table_error() {
    let session = fixture().await;

    let error = session
        .table_structure(SCHEMA, "structure_it_nope")
        .await
        .expect_err("the table does not exist");

    assert_eq!(
        error,
        DriverError::Query {
            message: "oxbow.structure_it_nope does not exist".into(),
            code: Some("42S02".into()),
        }
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_diagram_has_what_table_structure_says_about_each_table() {
    let session = fixture().await;
    let diagram = session
        .schema_diagram(SCHEMA)
        .await
        .unwrap_or_else(|error| panic!("the diagram failed: {error:?}"));
    assert_eq!(diagram.schema, SCHEMA);
    let table_names: Vec<&str> = diagram
        .tables
        .iter()
        .map(|table| table.name.as_str())
        .collect();
    let mut sorted = table_names.clone();
    sorted.sort_unstable();
    assert_eq!(table_names, sorted, "tables are sorted by name");

    for name in [
        "structure_it_tenants",
        "structure_it_orders",
        "structure_it_order_lines",
        "structure_it_open_orders",
    ] {
        let structure = structure(name).await;
        let table = diagram
            .tables
            .iter()
            .find(|table| table.name == name)
            .unwrap_or_else(|| panic!("{name} is not in the diagram"));
        assert_eq!(table.kind, structure.kind, "{name}");
        assert_eq!(table.comment, structure.comment, "{name}");
        assert_eq!(table.columns, structure.columns, "{name}");
        assert_eq!(table.primary_key, structure.primary_key, "{name}");
        assert_eq!(table.indexes, structure.indexes, "{name}");
        let declared: Vec<_> = diagram
            .foreign_keys
            .iter()
            .filter(|key| key.table == name)
            .cloned()
            .collect();
        assert_eq!(declared, structure.foreign_keys, "{name}");
    }
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_schema_that_does_not_exist_is_an_empty_diagram() {
    let session = fixture().await;

    let diagram = session.schema_diagram("no_such_schema_it").await.unwrap();

    assert!(diagram.tables.is_empty() && diagram.foreign_keys.is_empty());
}
