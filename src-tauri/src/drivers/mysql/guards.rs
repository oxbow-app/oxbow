//! Statements refused before they reach the server.
//!
//! Scripts with several statements are not checked here: every statement is prepared first, and MySQL
//! refuses to prepare more than one (`ER_PARSE_ERROR`), see `session.rs`. Splitting here would also reject a
//! single `CREATE PROCEDURE … BEGIN …; END`, whose body has semicolons.

use crate::domain::DriverError;

/// Fails for statements the driver must not send: empty ones and `LOAD DATA|XML LOCAL INFILE`.
pub(super) fn check_statement(sql: &str) -> Result<(), DriverError> {
    let statement = skip_leading_comments(sql);
    if statement.is_empty() {
        return Err(refused(if sql.trim().is_empty() {
            "the statement is empty"
        } else {
            "the statement is only comments"
        }));
    }
    if is_load_local_infile(statement) {
        // The client would have to read a file from this Mac and send it; the driver has no file handler
        // (so the server cannot read files either), but refusing up front gives a clear message.
        return Err(refused(
            "LOAD DATA LOCAL INFILE reads a file on this computer and is not supported; \
             use LOAD DATA INFILE with a file on the server",
        ));
    }
    Ok(())
}

fn refused(message: &str) -> DriverError {
    DriverError::Query {
        message: message.to_owned(),
        code: None,
    }
}

/// Whether the statement starts with `LOAD` and has the word `LOCAL` before `INFILE`. A false positive only
/// costs a clear error.
fn is_load_local_infile(statement: &str) -> bool {
    let mut words = words(statement);
    if !words
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("load"))
    {
        return false;
    }
    words
        .take_while(|word| !word.eq_ignore_ascii_case("infile"))
        .any(|word| word.eq_ignore_ascii_case("local"))
}

/// The keywords and identifiers of `sql`, in order: runs of letters, digits and `_`.
fn words(sql: &str) -> impl Iterator<Item = &str> {
    sql.split(|character: char| !(character.is_alphanumeric() || character == '_'))
        .filter(|word| !word.is_empty())
}

/// `sql` without the whitespace and comments before its first token: `-- …` and `# …` lines and `/* … */`
/// blocks. MySQL runs the contents of `/*! … */` (optionally versioned, `/*!80000 … */`), so only the opening
/// marker is skipped for those.
pub(super) fn skip_leading_comments(sql: &str) -> &str {
    let mut rest = sql.trim_start();
    loop {
        if let Some(executable) = rest.strip_prefix("/*!") {
            rest = executable.trim_start_matches(|character: char| character.is_ascii_digit());
        } else if let Some(comment) = rest.strip_prefix("/*") {
            rest = comment.find("*/").map_or("", |end| &comment[end + 2..]);
        } else if let Some(comment) = line_comment(rest) {
            rest = comment.find('\n').map_or("", |end| &comment[end..]);
        } else {
            return rest;
        }
        rest = rest.trim_start();
    }
}

/// The text after a `#` or `-- ` line-comment marker (MySQL needs whitespace after `--`).
fn line_comment(sql: &str) -> Option<&str> {
    if let Some(comment) = sql.strip_prefix('#') {
        return Some(comment);
    }
    let comment = sql.strip_prefix("--")?;
    (comment.is_empty() || comment.starts_with(char::is_whitespace)).then_some(comment)
}

#[cfg(test)]
mod tests {
    use super::check_statement;
    use crate::domain::DriverError;

    fn message(sql: &str) -> String {
        match check_statement(sql) {
            Err(DriverError::Query {
                message,
                code: None,
            }) => message,
            other => panic!("expected a refusal for {sql:?}, got {other:?}"),
        }
    }

    #[test]
    fn an_empty_statement_is_refused() {
        assert!(message("  \n\t").contains("empty"));
    }

    #[test]
    fn a_statement_of_only_comments_is_refused() {
        assert!(message("-- nothing\n# here\n/* at all */").contains("only comments"));
    }

    #[test]
    fn load_data_local_infile_is_refused() {
        assert!(
            message("LOAD DATA LOCAL INFILE '/etc/passwd' INTO TABLE t").contains("LOCAL INFILE")
        );
    }

    #[test]
    fn load_data_local_is_refused_in_any_case_and_with_modifiers() {
        message("load data low_priority local infile 'x.csv' into table t");
        message("LOAD XML LOCAL INFILE 'x.xml' INTO TABLE t");
    }

    #[test]
    fn load_data_local_is_refused_after_comments() {
        message("-- import\n/* the file */ # here\nLOAD DATA LOCAL INFILE 'x' INTO TABLE t");
    }

    #[test]
    fn load_data_local_is_refused_inside_an_executable_comment() {
        message("/*!80000 LOAD DATA LOCAL INFILE 'x' INTO TABLE t */");
    }

    #[test]
    fn load_data_from_a_server_file_is_allowed() {
        assert_eq!(
            check_statement("LOAD DATA INFILE '/var/lib/mysql-files/local.csv' INTO TABLE t"),
            Ok(())
        );
    }

    #[test]
    fn a_select_mentioning_load_local_infile_is_allowed() {
        assert_eq!(
            check_statement("SELECT 'LOAD DATA LOCAL INFILE' AS text"),
            Ok(())
        );
    }

    #[test]
    fn a_double_dash_without_space_is_not_a_comment() {
        // `--1` is minus minus one in MySQL, so the statement is not empty.
        assert_eq!(check_statement("--1"), Ok(()));
    }

    #[test]
    fn several_statements_are_left_to_the_server() {
        assert_eq!(check_statement("SELECT 1; SELECT 2"), Ok(()));
    }
}
