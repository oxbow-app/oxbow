use crate::domain::EngineKind;

use super::{StatementSpan, split_statements, syntax};

/// Splits a script that arrives in pieces, such as a file too large to hold in memory: each piece gives the
/// statements that end inside it, and says where the unfinished rest starts so the caller can prepend it
/// to the next piece. It remembers the terminator a MySQL `DELIMITER` line set, across pieces.
pub struct ScriptStream {
    engine: EngineKind,
    delimiter: Vec<u8>,
}

impl ScriptStream {
    pub fn new(engine: EngineKind) -> Self {
        Self {
            engine,
            delimiter: vec![b';'],
        }
    }

    /// The statements of `piece` that end in a terminator, and the offset where the rest of `piece` starts.
    /// `piece` must start where the previous call's rest started and end at a line break (or at the end of
    /// the script), so a `DELIMITER` line is never cut in two.
    pub fn terminated(&mut self, piece: &str) -> (Vec<StatementSpan>, usize) {
        syntax(self.engine).scan(piece, &mut self.delimiter)
    }

    /// The statement the script ends with when it has no terminator: `rest` is what the last call left.
    /// `None` when that is only whitespace and comments.
    pub fn last(&self, rest: &str) -> Option<StatementSpan> {
        // A terminator inside `rest` would have ended a statement in the last call, so this finds at most
        // the one unterminated statement, whatever the terminator is.
        split_statements(self.engine, rest).into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts<'a>(piece: &'a str, spans: &[StatementSpan]) -> Vec<&'a str> {
        spans.iter().map(|span| span.text(piece)).collect()
    }

    #[test]
    fn a_statement_cut_by_the_end_of_a_piece_is_left_for_the_next_one() {
        let mut stream = ScriptStream::new(EngineKind::Postgres);
        let piece = "SELECT 1;\nINSERT INTO t VALUES ('a;b'),\n";

        let (spans, rest) = stream.terminated(piece);

        assert_eq!(texts(piece, &spans), ["SELECT 1"]);
        assert_eq!(&piece[rest..], "\nINSERT INTO t VALUES ('a;b'),\n");
    }

    #[test]
    fn the_rest_joined_with_the_next_piece_gives_the_whole_statement() {
        let mut stream = ScriptStream::new(EngineKind::Postgres);
        let first = "INSERT INTO t VALUES\n(1),\n";
        let (spans, rest) = stream.terminated(first);
        assert!(spans.is_empty());

        let second = format!("{}(2);\nSELECT 2;\n", &first[rest..]);
        let (spans, rest) = stream.terminated(&second);

        assert_eq!(
            texts(&second, &spans),
            ["INSERT INTO t VALUES\n(1),\n(2)", "SELECT 2"]
        );
        assert_eq!(second[rest..].trim(), "");
    }

    #[test]
    fn a_delimiter_set_in_one_piece_holds_in_the_next() {
        let mut stream = ScriptStream::new(EngineKind::MySql);
        let first = "DELIMITER ;;\nCREATE TRIGGER t BEFORE INSERT ON a FOR EACH ROW BEGIN\n";
        let (spans, rest) = stream.terminated(first);
        assert!(spans.is_empty());

        let second = format!(
            "{}SET @x = 1; SET @y = 2;\nEND ;;\nDELIMITER ;\nSELECT 1;\n",
            &first[rest..]
        );
        let (spans, _) = stream.terminated(&second);

        assert_eq!(
            texts(&second, &spans),
            [
                "CREATE TRIGGER t BEFORE INSERT ON a FOR EACH ROW BEGIN\nSET @x = 1; SET @y = 2;\nEND",
                "SELECT 1"
            ]
        );
    }

    #[test]
    fn the_script_may_end_without_a_terminator() {
        let stream = ScriptStream::new(EngineKind::Sqlite);

        let last = stream.last("\n-- the end\nSELECT 1\n").unwrap();

        assert_eq!(
            last.text("\n-- the end\nSELECT 1\n"),
            "-- the end\nSELECT 1"
        );
        assert_eq!(stream.last("\n-- only a comment\n"), None);
    }
}
