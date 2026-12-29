use crate::domain::{Cell, ColumnMeta};

use super::value::cell_text_or;
use super::{ExportError, ExportOptions, ExportOutput, Exporter};

/// A GitHub-flavored Markdown table. A pipe or a backslash in a value is escaped with a backslash and a line
/// break becomes `<br>`, so every row stays on one line. NULL is an empty cell, or `NULL` with
/// `null_as_text`. The header row is always written: a Markdown table needs one.
pub struct MarkdownExporter {
    null_text: &'static str,
}

impl MarkdownExporter {
    pub fn new(options: &ExportOptions) -> Self {
        Self {
            null_text: if options.null_as_text { "NULL" } else { "" },
        }
    }
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '|' => escaped.push_str("\\|"),
            '\\' => escaped.push_str("\\\\"),
            '\r' => {
                chars.next_if_eq(&'\n');
                escaped.push_str("<br>");
            }
            '\n' => escaped.push_str("<br>"),
            c => escaped.push(c),
        }
    }
    escaped
}

fn line(cells: impl Iterator<Item = String>) -> String {
    let cells: Vec<String> = cells.collect();
    format!("| {} |\n", cells.join(" | "))
}

impl Exporter for MarkdownExporter {
    fn begin(&mut self, out: &mut ExportOutput, columns: &[ColumnMeta]) -> Result<(), ExportError> {
        let header = line(columns.iter().map(|column| escape(&column.name)));
        let rule = line(columns.iter().map(|_| "---".to_owned()));
        out.write_all(header.as_bytes())?;
        out.write_all(rule.as_bytes())?;
        Ok(())
    }

    fn row(&mut self, out: &mut ExportOutput, row: &[Cell]) -> Result<(), ExportError> {
        let text = line(
            row.iter()
                .map(|cell| escape(&cell_text_or(cell, self.null_text))),
        );
        out.write_all(text.as_bytes())?;
        Ok(())
    }

    fn finish(&mut self, _out: &mut ExportOutput) -> Result<(), ExportError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::samples::{columns, export_text, options, tricky_columns, tricky_row};

    #[test]
    fn tricky_values_stay_on_one_line_per_row() {
        let text = export_text(
            &mut MarkdownExporter::new(&options()),
            &tricky_columns(),
            &[tricky_row()],
        );

        assert_eq!(
            text,
            "| id | quote \"name\" | comma,semi;tab\t | lines | unicode | nothing | big | doc | raw | ratio | price |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | 1 | say \"hi\" | a,b;c\td | one<br>two<br>three | ñandú 🦀 <&> |  | 9007199254740993 | \
             {\"b\":[1,2],\"a\":12345678901234567890123} | 00abff | NaN | 12345678901234567890.50 |\n"
        );
    }

    #[test]
    fn pipes_and_backslashes_are_escaped() {
        let text = export_text(
            &mut MarkdownExporter::new(&options()),
            &columns(&["a|b"]),
            &[vec![Cell::Text(r"x|y\z".into())]],
        );

        assert_eq!(text, "| a\\|b |\n| --- |\n| x\\|y\\\\z |\n");
    }

    #[test]
    fn null_as_text_spells_null() {
        let options = ExportOptions {
            null_as_text: true,
            ..options()
        };

        let text = export_text(
            &mut MarkdownExporter::new(&options),
            &columns(&["a"]),
            &[vec![Cell::Null]],
        );

        assert!(text.ends_with("| NULL |\n"));
    }
}
