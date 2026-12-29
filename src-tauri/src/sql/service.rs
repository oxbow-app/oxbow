//! Statement splitting for the editor, in the editor's units.
//!
//! `crate::sql` works in UTF-8 byte offsets; JavaScript strings and CodeMirror positions are UTF-16 code
//! units. The conversion happens here, in both directions, so the frontend only ever sees UTF-16 offsets
//! and can pass them straight to `String.prototype.slice` or a CodeMirror selection.

use serde::Serialize;

use crate::domain::EngineKind;
use crate::sql::{self, Utf16Converter, utf16_to_byte};

/// One statement of a script as UTF-16 code unit offsets: `start` inclusive, `end` exclusive, trimmed of
/// surrounding whitespace and without the terminating delimiter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Utf16Span {
    pub start: usize,
    pub end: usize,
}

/// The statements of `script`, in order.
pub fn split_statements(engine: EngineKind, script: &str) -> Vec<Utf16Span> {
    let mut converter = Utf16Converter::new(script);
    sql::split_statements(engine, script)
        .into_iter()
        .map(|span| Utf16Span {
            start: converter.to_utf16(span.start),
            end: converter.to_utf16(span.end),
        })
        .collect()
}

/// The statement under `cursor`, a UTF-16 offset into `script` (rules in [`sql::statement_at`]).
pub fn statement_at(engine: EngineKind, script: &str, cursor: usize) -> Option<Utf16Span> {
    let span = sql::statement_at(engine, script, utf16_to_byte(script, cursor))?;
    let mut converter = Utf16Converter::new(script);
    Some(Utf16Span {
        start: converter.to_utf16(span.start),
        end: converter.to_utf16(span.end),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PG: EngineKind = EngineKind::Postgres;

    /// What JavaScript's `script.slice(start, end)` returns for a UTF-16 span.
    fn js_slice(script: &str, span: Utf16Span) -> String {
        let units: Vec<u16> = script.encode_utf16().collect();
        String::from_utf16(&units[span.start..span.end]).unwrap()
    }

    #[test]
    fn ascii_spans_match_the_byte_spans() {
        let spans = split_statements(PG, "SELECT 1; SELECT 2");

        assert_eq!(
            spans,
            vec![
                Utf16Span { start: 0, end: 8 },
                Utf16Span { start: 10, end: 18 }
            ]
        );
    }

    #[test]
    fn spans_after_non_ascii_text_are_in_utf16_units() {
        let script = "SELECT 'ñandú 🦀'; SELECT 'é'";

        let texts: Vec<String> = split_statements(PG, script)
            .into_iter()
            .map(|span| js_slice(script, span))
            .collect();

        assert_eq!(texts, vec!["SELECT 'ñandú 🦀'", "SELECT 'é'"]);
    }

    #[test]
    fn spans_differ_from_byte_offsets_after_non_ascii_text() {
        let script = "SELECT '🦀'; SELECT 2";

        let second = split_statements(PG, script)[1];

        // The crab is 4 bytes but 2 UTF-16 units, so the second statement starts 2 units earlier.
        assert_eq!(second, Utf16Span { start: 13, end: 21 });
        assert_eq!(sql::split_statements(PG, script)[1].start, 15);
    }

    #[test]
    fn statement_at_takes_a_utf16_cursor() {
        let script = "SELECT '🦀🦀🦀'; SELECT 2";
        // "SELECT 2" starts at UTF-16 offset 17 (byte 23), so UTF-16 offset 18 is inside it while byte
        // 18 would still be inside the first statement's string.
        let cursor = 18;

        let span = statement_at(PG, script, cursor).unwrap();

        assert_eq!(js_slice(script, span), "SELECT 2");
    }

    #[test]
    fn statement_at_a_cursor_inside_a_surrogate_pair_selects_its_statement() {
        let script = "SELECT '🦀'; SELECT 2";

        let span = statement_at(PG, script, 9).unwrap();

        assert_eq!(js_slice(script, span), "SELECT '🦀'");
    }

    #[test]
    fn statement_at_in_an_empty_script_is_none() {
        assert_eq!(statement_at(PG, "  -- nothing\n", 3), None);
    }

    #[test]
    fn spans_serialize_as_start_and_end() {
        let value = serde_json::to_value(Utf16Span { start: 1, end: 4 }).unwrap();

        assert_eq!(value, serde_json::json!({ "start": 1, "end": 4 }));
    }
}
