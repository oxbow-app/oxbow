use super::*;

const PG: EngineKind = EngineKind::Postgres;
const MY: EngineKind = EngineKind::MySql;

fn texts(engine: EngineKind, script: &str) -> Vec<&str> {
    split_statements(engine, script)
        .iter()
        .map(|span| span.text(script))
        .collect()
}

/// Runs `(script, expected statements)` rows against one engine.
fn check_table(engine: EngineKind, table: &[(&str, &[&str])]) {
    for (script, expected) in table {
        assert_eq!(&texts(engine, script), expected, "{engine:?}: {script:?}");
    }
}

/// Rows every engine must agree on.
const COMMON: &[(&str, &[&str])] = &[
    ("", &[]),
    ("   \n\t ", &[]),
    (";", &[]),
    (";;  ;", &[]),
    ("SELECT 1", &["SELECT 1"]),
    ("SELECT 1;", &["SELECT 1"]),
    ("SELECT 1; SELECT 2", &["SELECT 1", "SELECT 2"]),
    ("  SELECT 1 ;\n\n SELECT 2 ;  ", &["SELECT 1", "SELECT 2"]),
    ("SELECT 1;;SELECT 2", &["SELECT 1", "SELECT 2"]),
    // Single-quoted strings, with the doubled-quote escape.
    ("SELECT 'a;b'; SELECT 2", &["SELECT 'a;b'", "SELECT 2"]),
    (
        "SELECT 'it''s; ok'; SELECT 2",
        &["SELECT 'it''s; ok'", "SELECT 2"],
    ),
    ("SELECT ''; SELECT 2", &["SELECT ''", "SELECT 2"]),
    ("SELECT '''' ; SELECT 2", &["SELECT ''''", "SELECT 2"]),
    // Block comments.
    (
        "SELECT /* a; b */ 1; SELECT 2",
        &["SELECT /* a; b */ 1", "SELECT 2"],
    ),
    ("/* only; a comment */", &[]),
    ("/* c */ ; SELECT 1", &["SELECT 1"]),
    ("SELECT 1; /* trailing; */", &["SELECT 1"]),
    // Line comments.
    (
        "SELECT 1 -- a; b\n; SELECT 2",
        &["SELECT 1 -- a; b", "SELECT 2"],
    ),
    ("-- only; a comment", &[]),
    ("-- first\nSELECT 1;", &["-- first\nSELECT 1"]),
    ("SELECT 1; -- done", &["SELECT 1"]),
    ("SELECT 1 --", &["SELECT 1 --"]),
    (
        "SELECT 1 -- x\r\n; SELECT 2",
        &["SELECT 1 -- x", "SELECT 2"],
    ),
    // Trailing statement without a terminator, windows newlines.
    ("SELECT 1;\r\nSELECT 2\r\n", &["SELECT 1", "SELECT 2"]),
    // Unterminated tokens swallow the rest of the script.
    ("SELECT 'abc; SELECT 2", &["SELECT 'abc; SELECT 2"]),
    (
        "SELECT 1; SELECT 'abc; SELECT 2",
        &["SELECT 1", "SELECT 'abc; SELECT 2"],
    ),
    ("SELECT /* abc; SELECT 2", &["SELECT /* abc; SELECT 2"]),
    ("SELECT \"abc; SELECT 2", &["SELECT \"abc; SELECT 2"]),
    ("SELECT 'abc\\", &["SELECT 'abc\\"]),
    // Unicode.
    (
        "SELECT 'é;🙂'; SELECT 'ñ'",
        &["SELECT 'é;🙂'", "SELECT 'ñ'"],
    ),
    (
        "SELECT 1 AS \"naïve;\"; SELECT 2",
        &["SELECT 1 AS \"naïve;\"", "SELECT 2"],
    ),
    ("SELECT 🙂;SELECT é", &["SELECT 🙂", "SELECT é"]),
    ("é;🙂", &["é", "🙂"]),
    ("-- 🙂;\nSELECT 1", &["-- 🙂;\nSELECT 1"]),
    ("\u{a0}SELECT 1\u{a0};", &["SELECT 1"]),
    ("\u{a0};", &[]),
];

#[test]
fn postgres_common_rules() {
    check_table(PG, COMMON);
}

#[test]
fn mysql_common_rules() {
    check_table(MY, COMMON);
}

#[test]
fn double_quoted_identifiers_hide_semicolons_in_postgres() {
    check_table(
        PG,
        &[
            (
                "SELECT \"a;b\" FROM t; SELECT 2",
                &["SELECT \"a;b\" FROM t", "SELECT 2"],
            ),
            (
                "SELECT \"a\"\"; b\" ; SELECT 2",
                &["SELECT \"a\"\"; b\"", "SELECT 2"],
            ),
            // A backslash is just a character in PostgreSQL.
            ("SELECT \"a\\\"; SELECT 2", &["SELECT \"a\\\"", "SELECT 2"]),
        ],
    );
}

#[test]
fn postgres_backslash_is_literal_in_plain_strings() {
    check_table(
        PG,
        &[("SELECT 'a\\'; SELECT 2", &["SELECT 'a\\'", "SELECT 2"])],
    );
}

#[test]
fn postgres_nested_block_comments() {
    check_table(
        PG,
        &[
            (
                "SELECT /* a /* b; */ c; */ 1; SELECT 2",
                &["SELECT /* a /* b; */ c; */ 1", "SELECT 2"],
            ),
            ("/* /* */ ; SELECT 1", &[]),
            ("/* /* x; */ */ ; SELECT 1", &["SELECT 1"]),
        ],
    );
}

#[test]
fn postgres_escape_strings_honor_backslashes() {
    check_table(
        PG,
        &[
            (
                "SELECT E'it\\'s; ok'; SELECT 2",
                &["SELECT E'it\\'s; ok'", "SELECT 2"],
            ),
            (
                "SELECT e'a\\\\'; SELECT 2",
                &["SELECT e'a\\\\'", "SELECT 2"],
            ),
            (
                "SELECT E'it''s;'; SELECT 2",
                &["SELECT E'it''s;'", "SELECT 2"],
            ),
            // `NE'..'` is an identifier followed by a plain string, where a backslash is literal.
            ("SELECT NE'a\\'; SELECT 2", &["SELECT NE'a\\'", "SELECT 2"]),
        ],
    );
}

#[test]
fn postgres_dollar_quoted_strings() {
    check_table(
        PG,
        &[
            (
                "SELECT $$a; b$$; SELECT 2",
                &["SELECT $$a; b$$", "SELECT 2"],
            ),
            (
                "SELECT $tag$a; $$ b$tag$; SELECT 2",
                &["SELECT $tag$a; $$ b$tag$", "SELECT 2"],
            ),
            (
                "SELECT $a$ x $b$ ; $b$ y $a$; SELECT 2",
                &["SELECT $a$ x $b$ ; $b$ y $a$", "SELECT 2"],
            ),
            (
                "SELECT $_t1$;$_t1$; SELECT 2",
                &["SELECT $_t1$;$_t1$", "SELECT 2"],
            ),
            ("SELECT $é$;$é$; SELECT 2", &["SELECT $é$;$é$", "SELECT 2"]),
            // The closing tag is case-sensitive and must match exactly.
            (
                "SELECT $T$ ; $t$ ; $T$; SELECT 2",
                &["SELECT $T$ ; $t$ ; $T$", "SELECT 2"],
            ),
            ("SELECT $$$$; SELECT 2", &["SELECT $$$$", "SELECT 2"]),
            // Unterminated.
            ("SELECT $$ a; SELECT 2", &["SELECT $$ a; SELECT 2"]),
            (
                "SELECT $tag$ a; $tag SELECT 2",
                &["SELECT $tag$ a; $tag SELECT 2"],
            ),
        ],
    );
}

#[test]
fn postgres_parameters_are_not_dollar_quotes() {
    check_table(
        PG,
        &[
            ("SELECT $1; SELECT $2", &["SELECT $1", "SELECT $2"]),
            ("SELECT $1, $2; SELECT 2", &["SELECT $1, $2", "SELECT 2"]),
            ("SELECT $1$; SELECT 2", &["SELECT $1$", "SELECT 2"]),
            // A `$` inside an identifier is not a quote opener.
            ("SELECT a$b$c; SELECT 2", &["SELECT a$b$c", "SELECT 2"]),
            ("SELECT a$$; SELECT 2", &["SELECT a$$", "SELECT 2"]),
        ],
    );
}

#[test]
fn postgres_function_bodies_in_dollar_quotes() {
    let script = "CREATE FUNCTION f() RETURNS int AS $$\nBEGIN\n  PERFORM 1;\n  RETURN 2;\nEND;\n$$ LANGUAGE plpgsql;\nSELECT f();";
    let statements = texts(PG, script);
    assert_eq!(statements.len(), 2);
    assert!(statements[0].starts_with("CREATE FUNCTION"));
    assert!(statements[0].ends_with("LANGUAGE plpgsql"));
    assert_eq!(statements[1], "SELECT f()");
}

#[test]
fn postgres_begin_atomic_bodies_run_until_the_matching_end() {
    let atomic = "CREATE FUNCTION f(a int) RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT a; SELECT a + 1; END";
    let procedure = "CREATE OR REPLACE PROCEDURE p() LANGUAGE sql BEGIN ATOMIC INSERT INTO t VALUES (1); INSERT INTO t VALUES (2); END";
    let with_case = "create function g(a int) returns int language sql begin atomic select case when a > 1 then 1 else 0 end; select 2; end";
    let commented = "CREATE FUNCTION h() RETURNS int LANGUAGE sql BEGIN /* c */ ATOMIC SELECT 'end;'; -- end;\n SELECT 1; END";
    for body in [atomic, procedure, with_case, commented] {
        let script = format!("SELECT 0; {body}; SELECT 3");
        assert_eq!(texts(PG, &script), ["SELECT 0", body, "SELECT 3"], "{body}");
        let script = format!("{body};\n{body};");
        assert_eq!(texts(PG, &script), [body, body], "{body}");
    }
}

#[test]
fn postgres_begin_atomic_unterminated_swallows_the_rest() {
    let script = "CREATE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; SELECT 2;";
    assert_eq!(texts(PG, script), [script]);
}

#[test]
fn postgres_begin_without_atomic_is_a_normal_statement() {
    check_table(
        PG,
        &[
            ("BEGIN; SELECT 1; COMMIT;", &["BEGIN", "SELECT 1", "COMMIT"]),
            ("BEGIN ATOMIC; SELECT 1", &["BEGIN ATOMIC", "SELECT 1"]),
            // Only a CREATE FUNCTION/PROCEDURE head opens an atomic body.
            (
                "CREATE TABLE t (begin int, atomic int); SELECT 1",
                &["CREATE TABLE t (begin int, atomic int)", "SELECT 1"],
            ),
            (
                "CREATE FUNCTION f() RETURNS int AS 'select 1' LANGUAGE sql; SELECT 2",
                &[
                    "CREATE FUNCTION f() RETURNS int AS 'select 1' LANGUAGE sql",
                    "SELECT 2",
                ],
            ),
            (
                "CREATE FUNCTION f(begin int) RETURNS int LANGUAGE sql RETURN begin; SELECT atomic",
                &[
                    "CREATE FUNCTION f(begin int) RETURNS int LANGUAGE sql RETURN begin",
                    "SELECT atomic",
                ],
            ),
        ],
    );
}

#[test]
fn postgres_does_not_apply_mysql_rules() {
    check_table(
        PG,
        &[
            (
                "SELECT 1 # not a comment; SELECT 2",
                &["SELECT 1 # not a comment", "SELECT 2"],
            ),
            ("SELECT `a; SELECT 2", &["SELECT `a", "SELECT 2"]),
            ("DELIMITER $$\nSELECT 1$$", &["DELIMITER $$\nSELECT 1$$"]),
        ],
    );
}

#[test]
fn mysql_backslash_escapes_in_strings() {
    check_table(
        MY,
        &[
            (
                "SELECT 'it\\'s; ok'; SELECT 2",
                &["SELECT 'it\\'s; ok'", "SELECT 2"],
            ),
            (
                "SELECT \"say \\\"hi;\\\"\"; SELECT 2",
                &["SELECT \"say \\\"hi;\\\"\"", "SELECT 2"],
            ),
            ("SELECT 'a\\\\'; SELECT 2", &["SELECT 'a\\\\'", "SELECT 2"]),
            ("SELECT 'a;\\'", &["SELECT 'a;\\'"]),
        ],
    );
}

#[test]
fn mysql_double_quotes_are_strings_with_both_escapes() {
    check_table(
        MY,
        &[
            ("SELECT \"a;b\"; SELECT 2", &["SELECT \"a;b\"", "SELECT 2"]),
            (
                "SELECT \"a\"\";b\"; SELECT 2",
                &["SELECT \"a\"\";b\"", "SELECT 2"],
            ),
        ],
    );
}

#[test]
fn mysql_backtick_identifiers() {
    check_table(
        MY,
        &[
            (
                "SELECT `a;b` FROM t; SELECT 2",
                &["SELECT `a;b` FROM t", "SELECT 2"],
            ),
            ("SELECT `a``;b`; SELECT 2", &["SELECT `a``;b`", "SELECT 2"]),
            // No backslash escapes in backticks.
            ("SELECT `a\\`; SELECT 2", &["SELECT `a\\`", "SELECT 2"]),
            ("SELECT `a; SELECT 2", &["SELECT `a; SELECT 2"]),
        ],
    );
}

#[test]
fn mysql_hash_comments() {
    check_table(
        MY,
        &[
            (
                "SELECT 1 # a; b\n; SELECT 2",
                &["SELECT 1 # a; b", "SELECT 2"],
            ),
            ("# only; a comment", &[]),
            ("# c\nSELECT 1", &["# c\nSELECT 1"]),
            ("SELECT '#'; SELECT 2", &["SELECT '#'", "SELECT 2"]),
        ],
    );
}

#[test]
fn mysql_double_dash_needs_trailing_whitespace() {
    check_table(
        MY,
        &[
            ("SELECT 5--1; SELECT 2", &["SELECT 5--1", "SELECT 2"]),
            ("SELECT 5 --1; SELECT 2", &["SELECT 5 --1", "SELECT 2"]),
            ("SELECT 5 -- 1; SELECT 2", &["SELECT 5 -- 1; SELECT 2"]),
            ("SELECT 5 --\t1;\nSELECT 2", &["SELECT 5 --\t1;\nSELECT 2"]),
            ("SELECT 5 --\n; SELECT 2", &["SELECT 5 --", "SELECT 2"]),
            ("SELECT 5 --", &["SELECT 5 --"]),
            ("-- c\nSELECT 1", &["-- c\nSELECT 1"]),
            ("--1;", &["--1"]),
        ],
    );
}

#[test]
fn mysql_block_comments_do_not_nest() {
    check_table(
        MY,
        &[(
            "SELECT /* a /* b */ 1; */ SELECT 2",
            &["SELECT /* a /* b */ 1", "*/ SELECT 2"],
        )],
    );
}

#[test]
fn mysql_executable_comments_are_kept_as_statements() {
    check_table(
        MY,
        &[
            (
                "/*!40101 SET NAMES utf8 */; SELECT 1",
                &["/*!40101 SET NAMES utf8 */", "SELECT 1"],
            ),
            (
                "/*! SET x = 1; SET y = 2; */; SELECT 1",
                &["/*! SET x = 1; SET y = 2; */", "SELECT 1"],
            ),
            (
                "SELECT 1 /*!50000 , 2; */; SELECT 3",
                &["SELECT 1 /*!50000 , 2; */", "SELECT 3"],
            ),
            // Optimizer hints and plain comments are comments.
            ("/*+ hint */; SELECT 1", &["SELECT 1"]),
        ],
    );
}

#[test]
fn mysql_delimiter_command() {
    let procedure = "CREATE PROCEDURE p() BEGIN SELECT 1; SELECT 2; END";
    let script = format!("DELIMITER $$\n{procedure}$$\nDELIMITER ;\nSELECT 3;");
    assert_eq!(texts(MY, &script), [procedure, "SELECT 3"]);

    check_table(
        MY,
        &[
            (
                "delimiter //\nSELECT 1; SELECT 2//\nSELECT 3//",
                &["SELECT 1; SELECT 2", "SELECT 3"],
            ),
            ("DeLiMiTeR //\nSELECT 1//", &["SELECT 1"]),
            (
                "  \tDELIMITER $$  \r\nSELECT 1; SELECT 2$$\r\nDELIMITER ;\r\nSELECT 3;",
                &["SELECT 1; SELECT 2", "SELECT 3"],
            ),
            // Multi-character delimiters, also glued to a word.
            (
                "DELIMITER ;;\nSELECT 1; SELECT 2;;\nSELECT 3;;",
                &["SELECT 1; SELECT 2", "SELECT 3"],
            ),
            (
                "DELIMITER $$\nBEGIN x END$$\nSELECT 1$$",
                &["BEGIN x END", "SELECT 1"],
            ),
            // Only the first word of the argument counts.
            ("DELIMITER // trailing words\nSELECT 1//", &["SELECT 1"]),
            // Strings and comments still hide the custom delimiter.
            (
                "DELIMITER //\nSELECT '//'; SELECT 2 /* // */ //\nSELECT 3",
                &["SELECT '//'; SELECT 2 /* // */", "SELECT 3"],
            ),
            // The old terminator stops working, and DELIMITER lines are never statements.
            (
                "DELIMITER //\nDELIMITER ;\nSELECT 1; SELECT 2",
                &["SELECT 1", "SELECT 2"],
            ),
            ("DELIMITER //", &[]),
            ("DELIMITER", &[]),
            (
                "SELECT 1;\nDELIMITER //\nSELECT 2//\nDELIMITER ;\n",
                &["SELECT 1", "SELECT 2"],
            ),
            // Comments before the command do not stop it from being recognised.
            (
                "-- setup\nDELIMITER //\nSELECT 1; SELECT 2//",
                &["SELECT 1; SELECT 2"],
            ),
            // An argument with a backslash is rejected, so the delimiter stays.
            (
                "DELIMITER \\\nSELECT 1; SELECT 2",
                &["SELECT 1", "SELECT 2"],
            ),
            // Not a command: not at the start of a line, in the middle of a statement, or part of a longer word.
            (
                "SELECT 1 DELIMITER //\n; SELECT 2",
                &["SELECT 1 DELIMITER //", "SELECT 2"],
            ),
            (
                "SELECT\nDELIMITER //\n1; SELECT 2",
                &["SELECT\nDELIMITER //\n1", "SELECT 2"],
            ),
            ("DELIMITERS //\nSELECT 1;", &["DELIMITERS //\nSELECT 1"]),
            (
                "SELECT delimiter FROM t; SELECT 2",
                &["SELECT delimiter FROM t", "SELECT 2"],
            ),
            (
                "SELECT '\nDELIMITER //\n'; SELECT 2",
                &["SELECT '\nDELIMITER //\n'", "SELECT 2"],
            ),
        ],
    );
}

#[test]
fn mysql_compound_bodies_without_delimiter_stay_one_statement() {
    let procedure = "CREATE PROCEDURE p(IN n int)\nBEGIN\n  DECLARE i int DEFAULT 0;\n  IF n > 0 THEN\n    SELECT 1;\n  END IF;\n  WHILE i < n DO\n    SET i = i + 1;\n  END WHILE;\n  inner: BEGIN\n    SELECT CASE WHEN i > 1 THEN 'end;' ELSE 'x' END;\n  END inner;\n  CASE n WHEN 1 THEN SELECT 1; ELSE SELECT 2; END CASE;\n  REPEAT SET i = i - 1; UNTIL i = 0 END REPEAT;\n  l: LOOP LEAVE l; END LOOP;\nEND";
    let function = "create definer = `root`@`%` function f() returns int deterministic begin return if(1, 2, 3); end";
    let unquoted_definer = "CREATE DEFINER=root@localhost TRIGGER t BEFORE INSERT ON x FOR EACH ROW BEGIN SET NEW.a = 1; SET NEW.b = 2; END";
    let event = "CREATE EVENT e ON SCHEDULE EVERY 1 DAY DO BEGIN DELETE FROM t; DELETE FROM u; END";
    for body in [procedure, function, unquoted_definer, event] {
        let script = format!("SELECT 0; {body}; SELECT 3");
        assert_eq!(texts(MY, &script), ["SELECT 0", body, "SELECT 3"], "{body}");
        let script = format!("{body};\n{body}");
        assert_eq!(texts(MY, &script), [body, body], "{body}");
    }
}

#[test]
fn mysql_begin_outside_a_routine_is_a_normal_statement() {
    check_table(
        MY,
        &[
            ("BEGIN; SELECT 1; COMMIT;", &["BEGIN", "SELECT 1", "COMMIT"]),
            (
                "CREATE TABLE event (begin int, `end` int); SELECT 1",
                &["CREATE TABLE event (begin int, `end` int)", "SELECT 1"],
            ),
            (
                "CREATE FUNCTION f() RETURNS int RETURN 1; SELECT 2",
                &["CREATE FUNCTION f() RETURNS int RETURN 1", "SELECT 2"],
            ),
            (
                "CREATE TRIGGER t BEFORE INSERT ON x FOR EACH ROW SET NEW.a = CASE WHEN 1 THEN 2 END; SELECT 2",
                &[
                    "CREATE TRIGGER t BEFORE INSERT ON x FOR EACH ROW SET NEW.a = CASE WHEN 1 THEN 2 END",
                    "SELECT 2",
                ],
            ),
        ],
    );
}

#[test]
fn mysql_an_end_followed_by_a_semicolon_or_a_comma_is_not_end_if_or_end_case() {
    // `END;` then a statement that starts with IF, WHILE, REPEAT or CASE, and a CASE expression followed by
    // `, CASE` or `, IF(...)`: the word after END belongs to something else.
    let bodies = [
        "CREATE PROCEDURE p() BEGIN BEGIN SELECT 1; END; IF 1 THEN SELECT 2; END IF; END",
        "CREATE PROCEDURE p() BEGIN BEGIN SELECT 1; END; WHILE 0 DO SELECT 2; END WHILE; END",
        "CREATE PROCEDURE p() BEGIN BEGIN SELECT 1; END; CASE 1 WHEN 1 THEN SELECT 2; END CASE; END",
        "CREATE PROCEDURE p() BEGIN SELECT CASE WHEN 1 THEN 1 END, CASE WHEN 2 THEN 2 END; SELECT 3; END",
        "CREATE PROCEDURE p() BEGIN SELECT CASE WHEN 1 THEN 1 END, IF(1, 2, 3); SELECT 3; END",
    ];
    for body in bodies {
        let script = format!("{body};\nSELECT 4;");
        assert_eq!(texts(MY, &script), [body, "SELECT 4"], "{body}");
    }
}

#[test]
fn mysql_custom_delimiters_end_a_body_even_glued_to_end() {
    let procedure = "CREATE PROCEDURE p() BEGIN SELECT 1; SELECT 2; END";
    for delimiter in ["$$", "//", ";;"] {
        let script =
            format!("DELIMITER {delimiter}\n{procedure}{delimiter}\nDELIMITER ;\nSELECT 3;");
        assert_eq!(texts(MY, &script), [procedure, "SELECT 3"], "{delimiter}");
    }
    // A body the heuristic miscounts still ends at the custom delimiter.
    let script =
        "DELIMITER //\nCREATE PROCEDURE p() BEGIN CASE WHEN 1 THEN SELECT 1; END//\nSELECT 2//";
    assert_eq!(
        texts(MY, script),
        [
            "CREATE PROCEDURE p() BEGIN CASE WHEN 1 THEN SELECT 1; END",
            "SELECT 2"
        ]
    );
}

#[test]
fn mysql_delimiter_applies_only_to_mysql() {
    assert_eq!(
        texts(PG, "DELIMITER //\nSELECT 1;"),
        ["DELIMITER //\nSELECT 1"]
    );
}

#[test]
fn postgres_hash_and_backtick_are_ordinary_characters() {
    // Covered above for PG; here MySQL's `--` rule must not leak into PostgreSQL.
    check_table(PG, &[("SELECT 5--1; SELECT 2", &["SELECT 5--1; SELECT 2"])]);
}

#[test]
fn spans_are_trimmed_byte_offsets() {
    let script = "  SELECT 'é' ;\n\t SELECT 2  ";
    let spans = split_statements(PG, script);
    assert_eq!(
        spans,
        [
            StatementSpan { start: 2, end: 13 },
            StatementSpan { start: 18, end: 26 }
        ]
    );
    assert_eq!(&script[spans[0].start..spans[0].end], "SELECT 'é'");
    assert_eq!(spans[0].text(script), "SELECT 'é'");
    assert_eq!(spans[1].text(script), "SELECT 2");
}

#[test]
fn span_text_with_a_foreign_script_does_not_panic() {
    let span = StatementSpan { start: 5, end: 50 };
    assert_eq!(span.text("short"), "");
    assert_eq!(span.text("éééééééé"), "");
}

#[test]
fn offsets_after_a_delimiter_command_point_into_the_original_script() {
    let script = "DELIMITER //\nSELECT 'é'; SELECT 2//\nSELECT 3";
    let spans = split_statements(MY, script);
    assert_eq!(spans[0].start, 13);
    assert_eq!(spans[0].text(script), "SELECT 'é'; SELECT 2");
    assert_eq!(spans[1].text(script), "SELECT 3");
}

#[test]
fn statement_at_follows_the_documented_rule() {
    //             0         1         2
    //             0123456789012345678901
    let script = "SELECT 1;\n\nSELECT 2;\n";
    let first = StatementSpan { start: 0, end: 8 };
    let second = StatementSpan { start: 11, end: 19 };
    let cases = [
        (0, first),
        (4, first),
        (8, first),  // on the `;`
        (9, first),  // right after the `;`
        (10, first), // trailing whitespace belongs to the previous statement
        (11, second),
        (15, second),
        (19, second),
        (20, second),
        (21, second),
        (1000, second), // past the end
    ];
    for (cursor, expected) in cases {
        assert_eq!(
            statement_at(PG, script, cursor),
            Some(expected),
            "cursor {cursor}"
        );
        assert_eq!(
            statement_at(MY, script, cursor),
            Some(expected),
            "cursor {cursor}"
        );
    }
}

#[test]
fn statement_at_before_the_first_statement_selects_it() {
    let script = "  \n SELECT 1; SELECT 2";
    assert_eq!(
        statement_at(PG, script, 0).unwrap().text(script),
        "SELECT 1"
    );
    assert_eq!(
        statement_at(PG, script, 3).unwrap().text(script),
        "SELECT 1"
    );
}

#[test]
fn statement_at_a_comment_above_a_statement_selects_that_statement() {
    let script = "SELECT 1;\n-- next\nSELECT 2;";
    assert_eq!(
        statement_at(PG, script, 9).unwrap().text(script),
        "SELECT 1"
    );
    assert_eq!(
        statement_at(PG, script, 10).unwrap().text(script),
        "-- next\nSELECT 2"
    );
    assert_eq!(
        statement_at(PG, script, 12).unwrap().text(script),
        "-- next\nSELECT 2"
    );
}

#[test]
fn statement_at_ignores_semicolons_inside_strings_and_bodies() {
    let script = "SELECT 'a;b'; SELECT $$x; y$$";
    assert_eq!(
        statement_at(PG, script, 9).unwrap().text(script),
        "SELECT 'a;b'"
    );
    assert_eq!(
        statement_at(PG, script, 24).unwrap().text(script),
        "SELECT $$x; y$$"
    );
}

#[test]
fn statement_at_in_the_middle_of_a_multibyte_char_does_not_panic() {
    let script = "SELECT 'é'; SELECT '🙂'";
    for cursor in 0..=script.len() + 2 {
        assert!(statement_at(PG, script, cursor).is_some());
    }
}

#[test]
fn statement_at_is_none_without_statements() {
    for script in ["", "   ", "-- c", ";;", "DELIMITER //"] {
        assert_eq!(statement_at(MY, script, 0), None, "{script:?}");
        assert_eq!(statement_at(MY, script, 99), None, "{script:?}");
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Property-style tests (no extra dependencies)

/// Statements that are hard to split, each valid on its own for the engine.
const PG_POOL: &[&str] = &[
    "SELECT 1",
    "SELECT 'a;b'",
    "SELECT 'it''s;' AS \"x;y\"",
    "SELECT E'a\\';b'",
    "SELECT $$a;b$$",
    "SELECT $f$ ; $$ ; $f$",
    "SELECT $1, $2",
    "SELECT /* a; /* nested; */ b; */ 1",
    "SELECT 1 -- trailing; comment\n, 2",
    "CREATE FUNCTION f() RETURNS int AS $$ BEGIN RETURN 1; END; $$ LANGUAGE plpgsql",
    "CREATE FUNCTION g(a int) RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT a; SELECT CASE WHEN a > 1 THEN 1 ELSE 0 END; END",
    "SELECT 'é;🙂', \"ñ;\"",
    "SELECT $é$ ; $é$",
];

const MYSQL_POOL: &[&str] = &[
    "SELECT 1",
    "SELECT 'a;b'",
    "SELECT 'it\\'s;' , \"x\\\";y\", 'q'';'",
    "SELECT `a;b`, `c``;d`",
    "SELECT 1 # trailing; comment\n, 2",
    "SELECT 5--1",
    "SELECT 1 -- trailing; comment\n, 2",
    "SELECT /* a; b */ 1",
    "/*!40101 SET NAMES utf8; */",
    "SELECT 'é;🙂', `ñ;`",
];

const SEPARATORS: &[&str] = &[";", ";\n", " ;\n\n", ";\r\n", "  ;  "];

/// A tiny deterministic generator, enough to shuffle choices without a dependency.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % bound
    }
}

fn round_trip(engine: EngineKind, pool: &[&str], separators: &[&str]) {
    let mut rng = Lcg(42);
    for _ in 0..500 {
        let count = 1 + rng.next(6);
        let chosen: Vec<&str> = (0..count).map(|_| pool[rng.next(pool.len())]).collect();
        let mut script = String::new();
        for (index, statement) in chosen.iter().enumerate() {
            script.push_str(statement);
            if index + 1 < chosen.len() || rng.next(2) == 0 {
                script.push_str(separators[rng.next(separators.len())]);
            }
        }
        assert_eq!(texts(engine, &script), chosen, "{engine:?}: {script:?}");
    }
}

#[test]
fn postgres_round_trips_joined_statements() {
    round_trip(PG, PG_POOL, SEPARATORS);
}

#[test]
fn mysql_round_trips_joined_statements() {
    round_trip(MY, MYSQL_POOL, SEPARATORS);
}

#[test]
fn every_prefix_of_a_tricky_script_splits_safely() {
    let scripts = [
        "SELECT 'é;🙂' ; E'a\\'' ; $é$ x $é$; /* a /* b */ */ ; \"ñ\" -- 🙂\n; CREATE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; END; SELECT $1",
        "DELIMITER //\nSELECT 'é;🙂' // `ñ` # 🙂\n/*! x */ // DELIMITER ;\nSELECT \"a\\\"🙂\"; -- ✓\n",
    ];
    for script in scripts {
        for engine in [PG, MY] {
            for end in (0..=script.len()).filter(|&end| script.is_char_boundary(end)) {
                let prefix = &script[..end];
                let spans = split_statements(engine, prefix);
                let mut previous_end = 0;
                for span in &spans {
                    assert!(span.start < span.end, "{engine:?} {prefix:?}");
                    assert!(span.start >= previous_end, "{engine:?} {prefix:?}");
                    assert!(prefix.is_char_boundary(span.start), "{engine:?} {prefix:?}");
                    assert!(prefix.is_char_boundary(span.end), "{engine:?} {prefix:?}");
                    assert_eq!(span.text(prefix), prefix[span.start..span.end].trim());
                    previous_end = span.end;
                }
                for cursor in 0..=prefix.len() {
                    let _ = statement_at(engine, prefix, cursor);
                }
            }
        }
    }
}

#[test]
fn raw_bytes_of_multibyte_text_never_panic() {
    // Every position of every multibyte character sits next to ASCII specials.
    for engine in [PG, MY] {
        for fragment in ["é", "🙂", "漢", "\u{a0}"] {
            for special in ["'", "\"", "`", "$", "/*", "--", "#", "\\", ";", "$$", "E'"] {
                let script = format!("{special}{fragment}{special}{fragment};{fragment}{special}");
                for span in split_statements(engine, &script) {
                    let _ = span.text(&script);
                }
            }
        }
    }
}

#[test]
fn plain_conditions_pass_on_both_engines() {
    let common = [
        "total > 20 AND paid_at IS NULL",
        "name = 'a;b'",
        "name = 'it''s;'",
        "\"we;ird\" > 1",
        "total > 20 /* ; */",
        "total > 20 -- ; and an unclosed ' quote",
        "(a = 1 OR b = 2) AND c IN (1, 2)",
        "note = ')'",
        "",
    ];
    for engine in [PG, MY] {
        for text in common {
            assert_eq!(
                check_condition(engine, text),
                Ok(()),
                "{engine:?}: {text:?}"
            );
        }
    }
    for text in [
        "body = $$;$$",
        "body = $x$;)$x$",
        r"note = E'\';'",
        "id = $1",
    ] {
        assert_eq!(check_condition(PG, text), Ok(()), "{text:?}");
    }
    for text in ["`we;ird` = 1", r"note = 'a\';'", "total > 1 # ;"] {
        assert_eq!(check_condition(MY, text), Ok(()), "{text:?}");
    }
}

#[test]
fn a_bare_semicolon_is_rejected_on_both_engines() {
    for engine in [PG, MY] {
        for text in ["a = 1; drop table t", "a = 1;", ";", "x IN (1);-- c"] {
            assert_eq!(
                check_condition(engine, text),
                Err(ConditionIssue::Semicolon),
                "{engine:?}: {text:?}"
            );
        }
    }
}

#[test]
fn an_open_string_or_comment_is_rejected() {
    for engine in [PG, MY] {
        for text in ["name = 'abc", "\"col = 1", "a = 1 /* hides the rest"] {
            assert_eq!(
                check_condition(engine, text),
                Err(ConditionIssue::Unterminated),
                "{engine:?}: {text:?}"
            );
        }
    }
    assert_eq!(
        check_condition(PG, "body = $x$ open"),
        Err(ConditionIssue::Unterminated)
    );
    assert_eq!(
        check_condition(MY, "`col = 1"),
        Err(ConditionIssue::Unterminated)
    );
}

#[test]
fn unbalanced_parentheses_are_rejected() {
    for engine in [PG, MY] {
        for text in ["a = 1) OR (1 = 1", "(a = 1", "a = 1)"] {
            assert_eq!(
                check_condition(engine, text),
                Err(ConditionIssue::UnbalancedParentheses),
                "{engine:?}: {text:?}"
            );
        }
    }
}

#[test]
fn a_mysql_executable_comment_is_rejected() {
    assert_eq!(
        check_condition(MY, "a = 1 /*! ; drop table t */"),
        Err(ConditionIssue::ExecutableComment)
    );
    assert_eq!(check_condition(PG, "a = 1 /*! x */"), Ok(()));
}

#[test]
fn the_engine_decides_what_hides_a_semicolon() {
    // A backslash escapes the quote in MySQL strings only, so in PostgreSQL the string ends at `\'`.
    assert_eq!(
        check_condition(PG, r"a = 'x\'; drop table t; --'"),
        Err(ConditionIssue::Semicolon)
    );
    // In MySQL the same text is one closed string.
    assert_eq!(check_condition(MY, r"a = 'x\'; drop table t; --'"), Ok(()));
    // `--` needs a space after it to start a MySQL comment.
    assert_eq!(check_condition(MY, "a--;"), Err(ConditionIssue::Semicolon));
    assert_eq!(check_condition(PG, "a--;"), Ok(()));
}

// ---------------------------------------------------------------------------------------------------------------
// classify_statement

fn kind(engine: EngineKind, sql: &str) -> Result<StatementKind, Rejection> {
    classify_statement(engine, sql)
}

#[test]
fn reads_are_classified_as_reads_in_both_engines() {
    let reads = [
        "SELECT * FROM users WHERE id = 1",
        "  select 1;  ",
        "WITH recent AS (SELECT * FROM orders) SELECT count(*) FROM recent",
        "VALUES (1, 2)",
        "SHOW TABLES",
        "EXPLAIN SELECT * FROM users",
        "SELECT replace(name, 'a', 'b') FROM users",
        "SELECT 'insert into x; delete from y' AS text",
        "SELECT 1 -- update everything\n",
        "SELECT 1 /* drop table users */",
        "SELECT \"update\" FROM t",
        "(SELECT 1) UNION (SELECT 2)",
    ];
    for engine in [PG, MY] {
        for sql in reads {
            assert_eq!(
                kind(engine, sql),
                Ok(StatementKind::Read),
                "{engine:?}: {sql}"
            );
        }
    }
    assert_eq!(kind(PG, "TABLE users"), Ok(StatementKind::Read));
    assert_eq!(kind(MY, "DESCRIBE users"), Ok(StatementKind::Read));
    assert_eq!(kind(MY, "SELECT `delete` FROM t"), Ok(StatementKind::Read));
    assert_eq!(
        kind(PG, "SELECT $$ delete from users $$"),
        Ok(StatementKind::Read)
    );
}

#[test]
fn writes_and_schema_changes_are_told_apart_from_reads() {
    for engine in [PG, MY] {
        assert_eq!(
            kind(engine, "INSERT INTO t VALUES (1)"),
            Ok(StatementKind::Write)
        );
        assert_eq!(kind(engine, "update t set a = 1"), Ok(StatementKind::Write));
        assert_eq!(kind(engine, "DELETE FROM t"), Ok(StatementKind::Write));
        assert_eq!(kind(engine, "DROP TABLE t"), Ok(StatementKind::Schema));
        assert_eq!(kind(engine, "TRUNCATE t"), Ok(StatementKind::Schema));
        assert_eq!(
            kind(engine, "GRANT SELECT ON t TO u"),
            Ok(StatementKind::Schema)
        );
    }
    assert_eq!(
        kind(MY, "REPLACE INTO t VALUES (1)"),
        Ok(StatementKind::Write)
    );
}

#[test]
fn reads_that_write_lock_or_run_are_rejected() {
    let cases = [
        (
            "WITH gone AS (DELETE FROM t RETURNING *) SELECT * FROM gone",
            "DELETE",
        ),
        ("SELECT * INTO copy FROM t", "INTO"),
        ("SELECT * FROM t FOR UPDATE", "UPDATE"),
        ("SELECT * FROM t FOR SHARE", "SHARE"),
        ("EXPLAIN ANALYZE SELECT * FROM t", "ANALYZE"),
        ("EXPLAIN (ANALYZE, BUFFERS) SELECT 1", "ANALYZE"),
    ];
    for (sql, word) in cases {
        assert_eq!(
            kind(PG, sql),
            Err(Rejection::ForbiddenInRead(word.into())),
            "{sql}"
        );
    }
    assert_eq!(
        kind(MY, "SELECT * FROM t INTO OUTFILE '/tmp/x'"),
        Err(Rejection::ForbiddenInRead("INTO".into()))
    );
    assert_eq!(
        kind(MY, "SELECT * FROM t LOCK IN SHARE MODE"),
        Err(Rejection::ForbiddenInRead("LOCK".into()))
    );
}

#[test]
fn functions_with_effects_outside_the_transaction_are_rejected() {
    assert_eq!(
        kind(PG, "SELECT pg_terminate_backend(42)"),
        Err(Rejection::ForbiddenFunction("pg_terminate_backend".into()))
    );
    assert_eq!(
        kind(PG, "SELECT pg_catalog.PG_READ_FILE('/etc/passwd')"),
        Err(Rejection::ForbiddenFunction("pg_read_file".into()))
    );
    assert_eq!(
        kind(PG, "SELECT \"pg_terminate_backend\"(42)"),
        Err(Rejection::ForbiddenFunction("pg_terminate_backend".into()))
    );
    assert_eq!(
        kind(MY, "SELECT LOAD_FILE('/etc/passwd')"),
        Err(Rejection::ForbiddenFunction("load_file".into()))
    );
}

#[test]
fn anything_but_exactly_one_known_statement_is_rejected() {
    assert_eq!(
        kind(PG, "SELECT 1; SELECT 2"),
        Err(Rejection::NotOneStatement)
    );
    assert_eq!(
        kind(PG, "SELECT 1; DROP TABLE t"),
        Err(Rejection::NotOneStatement)
    );
    assert_eq!(kind(PG, "   -- nothing\n"), Err(Rejection::NotOneStatement));
    for (sql, start) in [
        ("SET search_path = evil", "SET"),
        ("LOCK TABLE t", "LOCK"),
        ("CALL p()", "CALL"),
        ("DO $$ BEGIN END $$", "DO"),
        ("COPY t TO '/tmp/x'", "COPY"),
        ("BEGIN", "BEGIN"),
        ("VACUUM t", "VACUUM"),
    ] {
        assert_eq!(
            kind(PG, sql),
            Err(Rejection::UnsupportedStatement(start.into())),
            "{sql}"
        );
    }
    assert!(matches!(
        kind(PG, "\"users\""),
        Err(Rejection::UnsupportedStatement(_))
    ));
}

#[test]
fn mysql_executable_comments_are_rejected() {
    assert_eq!(
        kind(MY, "SELECT 1 /*! , (SELECT 1 INTO OUTFILE '/tmp/x') */"),
        Err(Rejection::ExecutableComment)
    );
    assert_eq!(
        kind(MY, "SELECT 1 /*+ MAX_EXECUTION_TIME(10) */"),
        Ok(StatementKind::Read)
    );
}

// ---------------------------------------------------------------------------------------------------------------
// classify_row_change

#[test]
fn plain_inserts_updates_and_deletes_are_row_changes_in_both_engines() {
    for engine in [PG, MY] {
        for sql in [
            "INSERT INTO t (a) VALUES (1)",
            "insert into t select * from s",
            "UPDATE t SET a = 1 WHERE id = 2;",
            "DELETE FROM t WHERE id = 2",
            "UPDATE t SET note = 'returning; drop table t' WHERE id = 1",
            "UPDATE t SET \"returning\" = 1",
        ] {
            assert_eq!(
                classify_row_change(engine, sql),
                Ok(()),
                "{engine:?}: {sql}"
            );
        }
    }
    assert_eq!(
        classify_row_change(
            PG,
            "INSERT INTO t VALUES (1) ON CONFLICT (id) DO UPDATE SET a = 2"
        ),
        Ok(())
    );
    assert_eq!(
        classify_row_change(MY, "INSERT INTO t VALUES (1) ON DUPLICATE KEY UPDATE a = 2"),
        Ok(())
    );
}

#[test]
fn everything_but_a_plain_row_change_is_rejected() {
    let not_row_changes = [
        ("SELECT 1", "SELECT"),
        ("CREATE TABLE t (id int)", "CREATE"),
        ("DROP TABLE t", "DROP"),
        ("ALTER TABLE t ADD c int", "ALTER"),
        ("TRUNCATE t", "TRUNCATE"),
        ("GRANT SELECT ON t TO u", "GRANT"),
        (
            "MERGE INTO t USING s ON t.id = s.id WHEN MATCHED THEN DELETE",
            "MERGE",
        ),
        (
            "WITH gone AS (DELETE FROM t RETURNING *) SELECT * FROM gone",
            "WITH",
        ),
    ];
    for (sql, word) in not_row_changes {
        assert_eq!(
            classify_row_change(PG, sql),
            Err(Rejection::NotRowChange(word.into())),
            "{sql}"
        );
    }
    assert_eq!(
        classify_row_change(MY, "REPLACE INTO t VALUES (1)"),
        Err(Rejection::NotRowChange("REPLACE".into()))
    );
    for (sql, start) in [
        ("SET search_path = evil", "SET"),
        ("LOCK TABLE t", "LOCK"),
        ("CALL p()", "CALL"),
        ("COPY t FROM '/tmp/x'", "COPY"),
        ("BEGIN", "BEGIN"),
        ("COMMIT", "COMMIT"),
        ("ROLLBACK", "ROLLBACK"),
        ("START TRANSACTION", "START"),
        ("DO $$ BEGIN END $$", "DO"),
    ] {
        assert_eq!(
            classify_row_change(PG, sql),
            Err(Rejection::UnsupportedStatement(start.into())),
            "{sql}"
        );
    }
    assert_eq!(
        classify_row_change(MY, "LOAD DATA INFILE '/tmp/x' INTO TABLE t"),
        Err(Rejection::UnsupportedStatement("LOAD".into()))
    );
}

#[test]
fn several_statements_are_rejected_as_a_row_change() {
    for sql in [
        "UPDATE t SET a = 1; DROP TABLE t",
        "UPDATE t SET a = 1; COMMIT",
        "DELETE FROM t; DELETE FROM s",
    ] {
        assert_eq!(
            classify_row_change(PG, sql),
            Err(Rejection::NotOneStatement),
            "{sql}"
        );
    }
    assert_eq!(classify_row_change(MY, ""), Err(Rejection::NotOneStatement));
}

#[test]
fn row_changes_that_return_rows_or_write_files_are_rejected() {
    assert_eq!(
        classify_row_change(PG, "UPDATE t SET a = 1 RETURNING *"),
        Err(Rejection::ForbiddenInRowChange("RETURNING".into()))
    );
    assert_eq!(
        classify_row_change(PG, "delete from t returning id"),
        Err(Rejection::ForbiddenInRowChange("RETURNING".into()))
    );
    assert_eq!(
        classify_row_change(MY, "INSERT INTO t SELECT * FROM s INTO OUTFILE '/tmp/x'"),
        Err(Rejection::ForbiddenInRowChange("OUTFILE".into()))
    );
    assert_eq!(
        classify_row_change(MY, "INSERT INTO t SELECT * FROM s INTO DUMPFILE '/tmp/x'"),
        Err(Rejection::ForbiddenInRowChange("DUMPFILE".into()))
    );
}

#[test]
fn row_changes_keep_the_checks_every_statement_has() {
    assert_eq!(
        classify_row_change(PG, "UPDATE t SET a = pg_read_file('/etc/passwd')"),
        Err(Rejection::ForbiddenFunction("pg_read_file".into()))
    );
    assert_eq!(
        classify_row_change(MY, "INSERT INTO t VALUES (LOAD_FILE('/etc/passwd'))"),
        Err(Rejection::ForbiddenFunction("load_file".into()))
    );
    assert_eq!(
        classify_row_change(MY, "DELETE FROM t /*! , t2 */"),
        Err(Rejection::ExecutableComment)
    );
}

#[test]
fn named_words_are_the_names_outside_strings_and_comments() {
    assert_eq!(
        named_words(
            PG,
            r#"SELECT "Secret", a.b FROM s.t -- people
            WHERE x = 'people' AND y = $$people$$"#
        ),
        [
            "SELECT", "Secret", "a", "b", "FROM", "s", "t", "WHERE", "x", "AND", "y"
        ]
    );
    // In MySQL a double-quoted string reads as a name: one more name, never one less.
    assert_eq!(
        named_words(MY, "SELECT `secret` FROM t /* people */ WHERE n = \"x\""),
        ["SELECT", "secret", "FROM", "t", "WHERE", "n", "x"]
    );
}
