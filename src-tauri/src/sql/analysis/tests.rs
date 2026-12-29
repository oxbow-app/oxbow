use std::collections::HashMap;

use crate::domain::EngineKind;

use super::{Catalog, ScriptCheck, SqlProblem, TableColumns, check_script};

const PG: EngineKind = EngineKind::Postgres;
const MY: EngineKind = EngineKind::MySql;
const MARIA: EngineKind = EngineKind::MariaDb;
const LITE: EngineKind = EngineKind::Sqlite;

/// The tables every test catalog has, with their columns.
const TABLES: &[(&str, &[&str])] = &[
    (
        "customers",
        &["id", "name", "email", "country", "created_at"],
    ),
    (
        "orders",
        &["id", "customer_id", "total", "status", "created_at"],
    ),
    (
        "order_items",
        &["order_id", "product_id", "quantity", "price"],
    ),
    ("products", &["id", "name", "price", "category_id"]),
    ("categories", &["id", "name", "parent_id"]),
    ("employees", &["id", "name", "manager_id", "salary", "dept"]),
    ("active_customers", &["id", "name"]),
];

/// The catalog the editor would send for `engine`, with every column loaded: the default schema holds
/// `TABLES`, and (except in SQLite, which lists only `main`) `sales` holds `invoices`.
fn full_catalog(engine: EngineKind) -> Catalog {
    let default_schema = match engine {
        EngineKind::Postgres => "public",
        EngineKind::MySql | EngineKind::MariaDb => "shop",
        EngineKind::Sqlite => "main",
    };
    let mut tables: Vec<(&str, &str, &[&str])> = TABLES
        .iter()
        .map(|(table, columns)| (default_schema, *table, *columns))
        .collect();
    if engine != EngineKind::Sqlite {
        tables.push(("sales", "invoices", &["id", "order_id", "amount"]));
    }
    let mut schemas: HashMap<String, Vec<String>> = HashMap::new();
    for (schema, table, _) in &tables {
        schemas
            .entry((*schema).to_owned())
            .or_default()
            .push((*table).to_owned());
    }
    let columns = tables
        .iter()
        .map(|(schema, table, columns)| TableColumns {
            schema: (*schema).to_owned(),
            table: (*table).to_owned(),
            columns: columns.iter().map(|column| (*column).to_owned()).collect(),
        })
        .collect();
    Catalog { schemas, columns }
}

/// The same catalog without any column loaded yet.
fn names_only(engine: EngineKind) -> Catalog {
    Catalog {
        columns: Vec::new(),
        ..full_catalog(engine)
    }
}

/// Each diagnostic as the text it marks and its problem.
fn marks(script: &str, check: &ScriptCheck) -> Vec<(String, SqlProblem)> {
    let units: Vec<u16> = script.encode_utf16().collect();
    check
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let text = String::from_utf16_lossy(&units[diagnostic.span.start..diagnostic.span.end]);
            (text, diagnostic.problem.clone())
        })
        .collect()
}

fn check(engine: EngineKind, script: &str) -> Vec<(String, SqlProblem)> {
    marks(
        script,
        &check_script(engine, script, Some(&full_catalog(engine))),
    )
}

fn marked_texts(engine: EngineKind, script: &str) -> Vec<String> {
    check(engine, script)
        .into_iter()
        .map(|(text, _)| text)
        .collect()
}

fn assert_clean(engine: EngineKind, script: &str) {
    let found = check(engine, script);
    assert!(found.is_empty(), "{engine:?} marked valid SQL: {found:#?}");
}

// ---------------------------------------------------------------------------------------------------------------
// The corpus: real, valid SQL per engine. Nothing in it may be marked.

#[test]
fn the_postgres_corpus_has_no_marks() {
    assert_clean(PG, include_str!("corpus/postgres.sql"));
}

#[test]
fn the_mysql_corpus_has_no_marks() {
    assert_clean(MY, include_str!("corpus/mysql.sql"));
}

#[test]
fn the_mysql_corpus_has_no_marks_on_mariadb() {
    assert_clean(MARIA, include_str!("corpus/mysql.sql"));
}

#[test]
fn the_sqlite_corpus_has_no_marks() {
    assert_clean(LITE, include_str!("corpus/sqlite.sql"));
}

#[test]
fn the_corpora_ask_for_no_columns_the_catalog_lacks() {
    for (engine, corpus) in [
        (PG, include_str!("corpus/postgres.sql")),
        (MY, include_str!("corpus/mysql.sql")),
        (LITE, include_str!("corpus/sqlite.sql")),
    ] {
        let whole = check_script(engine, corpus, Some(&full_catalog(engine)));
        assert!(whole.diagnostics.is_empty());
        assert!(whole.columns_needed.is_empty());
    }
}

#[test]
fn a_typo_put_in_front_of_each_corpus_is_found() {
    // Proves the corpora are really checked, not skipped as a whole.
    // Qualified, since the SQLite corpus attaches a database and unqualified names may then point there.
    for (engine, schema, corpus) in [
        (PG, "public", include_str!("corpus/postgres.sql")),
        (MY, "shop", include_str!("corpus/mysql.sql")),
        (LITE, "main", include_str!("corpus/sqlite.sql")),
    ] {
        let script = format!("SELECT nmae FROM {schema}.customers;\n{corpus}");
        assert_eq!(marked_texts(engine, &script), ["nmae"], "{engine:?}");
    }
}

#[test]
fn without_a_catalog_only_syntax_is_checked() {
    let script = "SELECT nope FROM missing; SELECT 'open";

    let found = marks(script, &check_script(PG, script, None));

    assert_eq!(
        found,
        [("'open".to_owned(), SqlProblem::UnterminatedString)]
    );
}

// ---------------------------------------------------------------------------------------------------------------
// Syntax

#[test]
fn an_unterminated_string_is_marked_to_the_end() {
    assert_eq!(
        check(PG, "SELECT 1;\nSELECT 'abc\nFROM customers"),
        [(
            "'abc\nFROM customers".to_owned(),
            SqlProblem::UnterminatedString
        )]
    );
}

#[test]
fn unterminated_names_and_comments_are_marked() {
    assert_eq!(
        check(MY, "SELECT `id FROM customers"),
        [(
            "`id FROM customers".to_owned(),
            SqlProblem::UnterminatedQuotedName
        )]
    );
    assert_eq!(
        check(PG, "SELECT 1 /* never closed"),
        [(
            "/* never closed".to_owned(),
            SqlProblem::UnterminatedComment
        )]
    );
    assert_eq!(
        check(LITE, "SELECT [id FROM customers"),
        [(
            "[id FROM customers".to_owned(),
            SqlProblem::UnterminatedQuotedName
        )]
    );
}

#[test]
fn an_unterminated_dollar_quote_is_a_string() {
    assert_eq!(marked_texts(PG, "SELECT $$ body"), ["$$ body"]);
}

#[test]
fn a_backslash_escaped_quote_does_not_close_a_mysql_string() {
    assert_eq!(marked_texts(MY, r"SELECT 'it\'s"), [r"'it\'s"]);
    assert_clean(PG, r"SELECT 'C:\'");
}

#[test]
fn a_nested_comment_must_close_every_level_in_postgres() {
    assert_eq!(check(PG, "SELECT 1 /* a /* b */").len(), 1);
    assert_clean(MY, "SELECT 1 /* a /* b */");
}

#[test]
fn unbalanced_parentheses_are_marked() {
    assert_eq!(
        check(PG, "SELECT count(id FROM customers"),
        [("(".to_owned(), SqlProblem::UnclosedParenthesis)]
    );
    assert_eq!(
        check(PG, "SELECT id) FROM customers"),
        [(")".to_owned(), SqlProblem::UnopenedParenthesis)]
    );
}

#[test]
fn parentheses_inside_strings_and_comments_do_not_count() {
    assert_clean(
        PG,
        "SELECT '(' AS a, \"x)\" FROM (SELECT 1 AS \"x)\") s -- )\n",
    );
}

#[test]
fn a_typo_in_the_first_word_is_marked() {
    assert_eq!(
        check(PG, "SELEC * FROM customers"),
        [(
            "SELEC".to_owned(),
            SqlProblem::UnknownStatement {
                word: "SELEC".to_owned()
            }
        )]
    );
}

#[test]
fn statement_words_of_any_engine_are_accepted() {
    for script in [
        "PRAGMA x",
        "SHOW TABLES",
        "VACUUM",
        "USE shop",
        "HANDLER t OPEN",
        "label: LOOP",
    ] {
        let found = check_script(PG, script, None);
        assert!(found.diagnostics.is_empty(), "{script}");
    }
}

#[test]
fn errors_after_copy_from_stdin_are_not_looked_for() {
    assert_clean(PG, "COPY customers FROM stdin;\n1\t'unclosed\n\\.\n");
}

#[test]
fn a_statement_with_an_executable_comment_is_left_alone() {
    assert_clean(MY, "SELECT /*!50000 nope */ id FROM missing_table");
}

// ---------------------------------------------------------------------------------------------------------------
// Tables and schemas

#[test]
fn a_missing_table_is_marked() {
    assert_eq!(
        check(PG, "SELECT * FROM custmers"),
        [(
            "custmers".to_owned(),
            SqlProblem::UnknownTable {
                schema: None,
                table: "custmers".to_owned()
            }
        )]
    );
}

#[test]
fn missing_tables_are_marked_in_every_kind_of_statement() {
    for engine in [PG, MY, LITE] {
        assert_eq!(
            marked_texts(
                engine,
                "SELECT 1 FROM nope1;\nINSERT INTO nope2 (a) VALUES (1);\nUPDATE nope3 SET a = 1;\n\
                 DELETE FROM nope4;\nSELECT * FROM customers c JOIN nope5 n ON n.id = c.id;\n\
                 SELECT * FROM customers WHERE id IN (SELECT id FROM nope6);"
            ),
            ["nope1", "nope2", "nope3", "nope4", "nope5", "nope6"],
            "{engine:?}"
        );
    }
}

#[test]
fn a_missing_table_in_a_known_schema_is_marked_whole() {
    assert_eq!(
        check(PG, "SELECT * FROM sales.invoice"),
        [(
            "sales.invoice".to_owned(),
            SqlProblem::UnknownTable {
                schema: Some("sales".to_owned()),
                table: "invoice".to_owned()
            }
        )]
    );
}

#[test]
fn a_missing_schema_is_marked_on_the_schema() {
    assert_eq!(
        check(MY, "SELECT * FROM sale.invoices"),
        [(
            "sale".to_owned(),
            SqlProblem::UnknownSchema {
                schema: "sale".to_owned()
            }
        )]
    );
}

#[test]
fn sqlite_never_reports_a_schema_it_may_not_list() {
    assert_clean(LITE, "SELECT * FROM other.things; SELECT * FROM temp.t");
    assert_eq!(marked_texts(LITE, "SELECT * FROM main.nope"), ["main.nope"]);
}

#[test]
fn table_names_ignore_case() {
    assert_clean(
        PG,
        "SELECT * FROM CUSTOMERS; SELECT * FROM \"Customers\"; SELECT * FROM Public.Orders",
    );
}

#[test]
fn a_cte_is_a_table() {
    assert_clean(
        PG,
        "WITH nope AS (SELECT 1 AS a), other (b) AS (SELECT a FROM nope) SELECT a FROM nope, other",
    );
}

#[test]
fn a_cte_is_not_in_reach_of_a_later_statement() {
    assert_eq!(
        marked_texts(PG, "WITH x AS (SELECT 1) SELECT * FROM x; SELECT * FROM x"),
        ["x"]
    );
}

#[test]
fn tables_the_script_creates_renames_or_mentions_elsewhere_are_not_marked() {
    for engine in [PG, MY, LITE] {
        assert_clean(
            engine,
            "SELECT * FROM later;\nCREATE TABLE later (a int);\nSELECT a FROM later;\n\
             CREATE TEMPORARY TABLE tmp AS SELECT 1 AS b;\nSELECT b FROM tmp;\n\
             ALTER TABLE customers RENAME TO clients;\nSELECT id FROM clients;",
        );
    }
}

#[test]
fn system_relations_are_not_marked() {
    assert_clean(
        PG,
        "SELECT * FROM pg_class; SELECT * FROM pg_catalog.nope; SELECT * FROM information_schema.nope",
    );
    assert_clean(
        MY,
        "SELECT * FROM mysql.nope; SELECT * FROM sys.nope; SELECT 1 FROM dual",
    );
    assert_clean(LITE, "SELECT * FROM sqlite_nope; SELECT * FROM temp.nope");
}

#[test]
fn a_changed_search_path_stops_unqualified_table_checks() {
    assert_clean(
        PG,
        "SET search_path TO elsewhere; SELECT * FROM somewhere_table",
    );
    assert_clean(MY, "USE other_db; SELECT * FROM somewhere_table");
    assert_eq!(
        marked_texts(MY, "USE other_db; SELECT * FROM shop.nope"),
        ["shop.nope"]
    );
}

#[test]
fn functions_in_from_are_not_tables() {
    assert_clean(
        PG,
        "SELECT * FROM generate_series(1, 3); SELECT * FROM my_function() AS f(a)",
    );
    assert_clean(
        LITE,
        "SELECT * FROM json_tree('{}'); SELECT * FROM pragma_index_list('x')",
    );
}

// ---------------------------------------------------------------------------------------------------------------
// Columns

#[test]
fn a_missing_qualified_column_is_marked() {
    assert_eq!(
        check(PG, "SELECT c.nmae FROM customers c"),
        [(
            "c.nmae".to_owned(),
            SqlProblem::UnknownColumn {
                column: "nmae".to_owned(),
                tables: vec!["c".to_owned()]
            }
        )]
    );
}

#[test]
fn a_missing_bare_column_is_marked_where_it_can_only_be_a_column() {
    assert_eq!(
        check(
            MY,
            "SELECT id, nmae FROM customers WHERE stauts = 1 ORDER BY craeted_at"
        ),
        [
            (
                "nmae".to_owned(),
                SqlProblem::UnknownColumn {
                    column: "nmae".to_owned(),
                    tables: vec!["customers".to_owned()]
                }
            ),
            (
                "stauts".to_owned(),
                SqlProblem::UnknownColumn {
                    column: "stauts".to_owned(),
                    tables: vec!["customers".to_owned()]
                }
            ),
            (
                "craeted_at".to_owned(),
                SqlProblem::UnknownColumn {
                    column: "craeted_at".to_owned(),
                    tables: vec!["customers".to_owned()]
                }
            ),
        ]
    );
}

#[test]
fn a_bare_column_is_looked_for_in_every_joined_table() {
    assert_clean(
        PG,
        "SELECT total, name FROM orders o JOIN customers c ON c.id = o.customer_id",
    );
    assert_eq!(
        check(
            PG,
            "SELECT nope FROM orders o JOIN customers c ON c.id = o.customer_id"
        ),
        [(
            "nope".to_owned(),
            SqlProblem::UnknownColumn {
                column: "nope".to_owned(),
                tables: vec!["o".to_owned(), "c".to_owned()]
            }
        )]
    );
}

#[test]
fn columns_are_checked_in_inserts_updates_and_deletes() {
    for engine in [PG, MY, LITE] {
        assert_eq!(
            marked_texts(
                engine,
                "INSERT INTO customers (name, emial) VALUES ('a', 'b');\n\
                 UPDATE customers SET nmae = 'x' WHERE contry = 'AR';\n\
                 DELETE FROM orders WHERE totl > 1;"
            ),
            ["emial", "nmae", "contry", "totl"],
            "{engine:?}"
        );
    }
}

#[test]
fn an_undefined_alias_is_marked_on_the_alias() {
    assert_eq!(
        check(PG, "SELECT x.id FROM customers c"),
        [(
            "x".to_owned(),
            SqlProblem::UnknownQualifier {
                name: "x".to_owned()
            }
        )]
    );
}

#[test]
fn an_alias_from_an_outer_query_is_in_reach() {
    assert_clean(
        PG,
        "SELECT * FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id AND total > 0 AND country = 'AR')",
    );
    assert_eq!(
        marked_texts(
            PG,
            "SELECT * FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.idd)"
        ),
        ["c.idd"]
    );
}

#[test]
fn an_alias_of_a_cte_is_not_in_reach_of_another_cte() {
    assert_eq!(
        marked_texts(
            PG,
            "WITH a AS (SELECT id FROM customers c), b AS (SELECT c.id FROM orders) SELECT 1"
        ),
        ["c"]
    );
}

#[test]
fn subquery_and_cte_columns_are_resolved() {
    assert_eq!(
        marked_texts(
            PG,
            "WITH r AS (SELECT customer_id, sum(total) AS spent FROM orders GROUP BY customer_id)\n\
             SELECT r.spent, r.spnt, s.n, s.m FROM r, (SELECT id AS n FROM products) s"
        ),
        ["r.spnt", "s.m"]
    );
}

#[test]
fn subquery_columns_are_unknown_when_any_item_is_unnamed() {
    assert_clean(
        PG,
        "SELECT s.count, s.anything FROM (SELECT count(*), id FROM products) s",
    );
    assert_clean(PG, "SELECT s.anything FROM (SELECT * FROM products) s");
}

#[test]
fn renamed_columns_replace_only_the_first_ones() {
    assert_clean(
        PG,
        "SELECT s.x, s.name FROM (SELECT id, name FROM products) AS s(x)",
    );
    assert_eq!(
        marked_texts(
            PG,
            "SELECT s.id FROM (SELECT id, name FROM products) AS s(x)"
        ),
        ["s.id"]
    );
}

#[test]
fn using_columns_are_checked_against_the_joined_table() {
    assert_eq!(
        marked_texts(PG, "SELECT * FROM customers JOIN orders USING (nope)"),
        ["nope"]
    );
}

#[test]
fn output_names_may_be_used_where_engines_allow_them() {
    assert_clean(
        PG,
        "SELECT total * 2 AS doubled FROM orders ORDER BY doubled",
    );
    assert_clean(
        MY,
        "SELECT count(*) AS n FROM orders GROUP BY status HAVING n > 1",
    );
    assert_clean(LITE, "SELECT total AS t FROM orders WHERE t > 1");
}

#[test]
fn a_compound_query_sorts_by_output_names() {
    assert_clean(
        PG,
        "SELECT id AS key FROM customers UNION SELECT id FROM orders ORDER BY key",
    );
}

#[test]
fn words_in_function_arguments_are_not_columns() {
    assert_clean(
        MY,
        "SELECT TIMESTAMPDIFF(MONTH, created_at, NOW()), CONVERT(name, CHAR), GET_FORMAT(DATE, 'EUR') FROM customers",
    );
    assert_clean(
        PG,
        "SELECT extract(epoch FROM created_at), normalize(name, NFKC) FROM customers",
    );
}

#[test]
fn keywords_in_operand_places_are_not_columns() {
    assert_clean(
        PG,
        "SELECT CASE WHEN id = 1 THEN NULL ELSE DEFAULT END FROM customers WHERE TRUE AND NOT FALSE AND email IS NOT NULL AND created_at < CURRENT_TIMESTAMP",
    );
}

#[test]
fn hidden_columns_are_columns() {
    assert_clean(PG, "SELECT ctid, xmin FROM customers WHERE oid > 0");
    assert_clean(LITE, "SELECT rowid, _rowid_ FROM customers");
    assert_clean(MY, "SELECT _rowid FROM customers");
}

#[test]
fn sqlite_double_quoted_text_may_be_a_string() {
    assert_clean(LITE, "SELECT * FROM customers WHERE name = \"Ana\"");
    assert_eq!(
        marked_texts(PG, "SELECT * FROM customers WHERE name = \"Ana\""),
        ["\"Ana\""]
    );
}

#[test]
fn mysql_double_quoted_text_is_a_string() {
    assert_clean(MY, "SELECT * FROM customers WHERE name = \"Ana\"");
}

#[test]
fn a_source_with_unknown_columns_stops_bare_column_checks() {
    assert_clean(
        PG,
        "SELECT anything FROM customers c, generate_series(1, 2) g",
    );
    assert_clean(
        PG,
        "SELECT anything FROM customers c JOIN somewhere_created_later s ON true; CREATE TABLE somewhere_created_later (x int)",
    );
    assert_clean(
        PG,
        "SELECT anything FROM customers c, ROWS FROM (generate_series(1, 2)) AS r",
    );
}

#[test]
fn a_table_present_in_two_schemas_is_not_checked_for_columns() {
    let mut catalog = full_catalog(PG);
    catalog
        .schemas
        .insert("archive".to_owned(), vec!["customers".to_owned()]);
    let script = "SELECT anything FROM customers";

    let found = check_script(PG, script, Some(&catalog));

    assert!(found.diagnostics.is_empty());
}

#[test]
fn columns_not_loaded_are_asked_for() {
    let script = "SELECT c.nope FROM customers c JOIN sales.invoices i ON i.order_id = c.id";

    let first = check_script(PG, script, Some(&names_only(PG)));

    assert!(first.diagnostics.is_empty());
    let mut asked: Vec<(String, String)> = first
        .columns_needed
        .iter()
        .map(|table| (table.schema.clone(), table.table.clone()))
        .collect();
    asked.sort();
    assert_eq!(
        asked,
        [
            ("public".to_owned(), "customers".to_owned()),
            ("sales".to_owned(), "invoices".to_owned())
        ]
    );
    let second = check_script(PG, script, Some(&full_catalog(PG)));
    assert_eq!(marks(script, &second).len(), 1);
}

#[test]
fn a_table_sent_without_columns_is_not_checked() {
    let mut catalog = names_only(PG);
    catalog.columns.push(TableColumns {
        schema: "public".to_owned(),
        table: "customers".to_owned(),
        columns: Vec::new(),
    });
    let found = check_script(PG, "SELECT c.nope FROM customers c", Some(&catalog));

    assert!(found.diagnostics.is_empty());
    assert!(found.columns_needed.is_empty());
}

#[test]
fn spans_are_in_utf16_units() {
    let script = "SELECT '🦀'; SELECT * FROM nope";

    let check = check_script(PG, script, Some(&full_catalog(PG)));

    assert_eq!(marks(script, &check)[0].0, "nope");
    assert_eq!(check.diagnostics[0].span.start, 27);
}

#[test]
fn routine_bodies_are_never_checked() {
    assert_clean(
        MY,
        "DELIMITER //\nCREATE PROCEDURE p() BEGIN SELECT nope FROM missing; END//\nDELIMITER ;\n",
    );
    assert_clean(
        PG,
        "CREATE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT nope FROM missing; END;",
    );
}

#[test]
fn problems_serialize_with_a_kind() {
    let value = serde_json::to_value(SqlProblem::UnknownTable {
        schema: None,
        table: "t".to_owned(),
    })
    .unwrap();

    assert_eq!(
        value,
        serde_json::json!({ "kind": "unknownTable", "schema": null, "table": "t" })
    );
}
