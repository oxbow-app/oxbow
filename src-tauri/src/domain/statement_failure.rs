use super::DriverError;

/// A statement the server rejected, and the line of the statement it pointed at when it said (1-based,
/// counting from the statement's first line).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{error}")]
pub struct StatementFailure {
    pub error: DriverError,
    pub line: Option<u32>,
}

impl From<DriverError> for StatementFailure {
    /// A failure without a line: the server did not point at one, or it failed before parsing.
    fn from(error: DriverError) -> Self {
        Self { error, line: None }
    }
}

/// The 1-based line of `statement` that character `position` (1-based, in characters, as PostgreSQL counts)
/// falls on; `None` when the position is outside the statement.
pub fn line_of_char(statement: &str, position: usize) -> Option<u32> {
    let index = position.checked_sub(1)?;
    if index > statement.chars().count() {
        return None;
    }
    let newlines = statement
        .chars()
        .take(index)
        .filter(|&character| character == '\n')
        .count();
    u32::try_from(newlines + 1).ok()
}

/// The 1-based line of `statement` that byte `offset` (0-based, as SQLite counts) falls on; `None` when the
/// offset is outside the statement.
pub fn line_of_byte(statement: &str, offset: usize) -> Option<u32> {
    let before = statement.get(..offset)?;
    u32::try_from(before.matches('\n').count() + 1).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_position_counts_the_lines_before_it() {
        let sql = "CREATE FUNCTION f()\nRETURNS int\nAS $$ selec 1 $$";

        assert_eq!(line_of_char(sql, 1), Some(1));
        assert_eq!(line_of_char(sql, 21), Some(2));
        assert_eq!(line_of_char(sql, 37), Some(3));
    }

    #[test]
    fn a_character_position_counts_characters_not_bytes() {
        let sql = "-- ñandú\nselec";

        assert_eq!(line_of_char(sql, 9), Some(1));
        assert_eq!(line_of_char(sql, 10), Some(2));
    }

    #[test]
    fn a_position_outside_the_statement_has_no_line() {
        assert_eq!(line_of_char("select", 0), None);
        assert_eq!(line_of_char("select", 9), None);
        assert_eq!(line_of_byte("select", 9), None);
    }

    #[test]
    fn a_byte_offset_counts_the_lines_before_it() {
        assert_eq!(
            line_of_byte("create trigger t\nbefore insert on x\nbegin", 18),
            Some(2)
        );
    }
}
