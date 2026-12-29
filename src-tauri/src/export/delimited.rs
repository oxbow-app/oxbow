//! The record writer CSV and TSV share: quoting by RFC 4180's rules with a configurable separator and line
//! end.

use std::io::Write;

use crate::domain::{Cell, ColumnMeta};

use super::ExportError;
use super::value::cell_text;

/// How one delimited format spells its records.
#[derive(Debug, Clone, Copy)]
pub struct Delimited {
    pub delimiter: char,
    pub line_end: &'static str,
    pub include_header: bool,
    /// `Some("NULL")` spells NULL out; `None` writes an empty unquoted field.
    pub null_text: Option<&'static str>,
    /// Starts the output with a UTF-8 byte order mark.
    pub byte_order_mark: bool,
}

/// UTF-8's byte order mark, U+FEFF.
const BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

impl Delimited {
    /// The start of the output: the byte order mark when asked for, then the header row when asked for.
    pub fn begin(&self, out: &mut dyn Write, columns: &[ColumnMeta]) -> Result<(), ExportError> {
        if self.byte_order_mark {
            out.write_all(BYTE_ORDER_MARK)?;
        }
        self.header(out, columns)
    }

    fn header(&self, out: &mut dyn Write, columns: &[ColumnMeta]) -> Result<(), ExportError> {
        if !self.include_header {
            return Ok(());
        }
        let names = columns.iter().map(|column| Some(column.name.as_str()));
        self.record(out, names)
    }

    pub fn row(&self, out: &mut dyn Write, row: &[Cell]) -> Result<(), ExportError> {
        let fields: Vec<Option<std::borrow::Cow<'_, str>>> = row.iter().map(cell_text).collect();
        self.record(out, fields.iter().map(|field| field.as_deref()))
    }

    /// `None` is NULL; an empty string is written as `""` so it stays distinct from NULL when NULL is an
    /// empty field (the convention of PostgreSQL's `COPY ... CSV`).
    fn record<'a>(
        &self,
        out: &mut dyn Write,
        fields: impl Iterator<Item = Option<&'a str>>,
    ) -> Result<(), ExportError> {
        let mut line = String::new();
        for (index, field) in fields.enumerate() {
            if index > 0 {
                line.push(self.delimiter);
            }
            match field {
                None => line.push_str(self.null_text.unwrap_or("")),
                Some(text) => self.push_field(&mut line, text),
            }
        }
        line.push_str(self.line_end);
        out.write_all(line.as_bytes())?;
        Ok(())
    }

    fn push_field(&self, line: &mut String, text: &str) {
        let quoted = text.is_empty()
            || self.null_text == Some(text)
            || text
                .chars()
                .any(|c| c == self.delimiter || matches!(c, '"' | '\n' | '\r'));
        if !quoted {
            line.push_str(text);
            return;
        }
        line.push('"');
        line.push_str(&text.replace('"', "\"\""));
        line.push('"');
    }
}
