use crate::domain::{Cell, ColumnMeta};

use super::delimited::Delimited;
use super::{ExportError, ExportOptions, ExportOutput, Exporter};

/// RFC 4180 CSV: CRLF line ends, a field is quoted when it holds the delimiter, a quote, CR or LF, or is
/// empty (so an empty string differs from NULL, which is an empty unquoted field unless `null_as_text`).
pub struct CsvExporter {
    record: Delimited,
}

impl CsvExporter {
    pub fn new(options: &ExportOptions) -> Self {
        Self {
            record: Delimited {
                delimiter: options.delimiter.as_char(),
                line_end: "\r\n",
                include_header: options.include_header,
                null_text: options.null_as_text.then_some("NULL"),
                byte_order_mark: options.byte_order_mark,
            },
        }
    }
}

impl Exporter for CsvExporter {
    fn begin(&mut self, out: &mut ExportOutput, columns: &[ColumnMeta]) -> Result<(), ExportError> {
        self.record.begin(out, columns)
    }

    fn row(&mut self, out: &mut ExportOutput, row: &[Cell]) -> Result<(), ExportError> {
        self.record.row(out, row)
    }

    fn finish(&mut self, _out: &mut ExportOutput) -> Result<(), ExportError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::CsvDelimiter;
    use crate::export::samples::{columns, export_text, options, tricky_columns, tricky_row};

    fn csv(options: &ExportOptions, names: &[&str], rows: &[Vec<Cell>]) -> String {
        export_text(&mut CsvExporter::new(options), &columns(names), rows)
    }

    #[test]
    fn a_byte_order_mark_comes_first_only_when_asked_for() {
        let with = ExportOptions {
            byte_order_mark: true,
            ..options()
        };
        let rows = [vec![Cell::Text("ñ".into())]];

        assert_eq!(csv(&with, &["a"], &rows), "\u{feff}a\r\nñ\r\n");
        assert_eq!(csv(&options(), &["a"], &rows), "a\r\nñ\r\n");
    }

    #[test]
    fn tricky_values_are_quoted_by_rfc_4180() {
        let text = export_text(
            &mut CsvExporter::new(&options()),
            &tricky_columns(),
            &[tricky_row()],
        );

        assert_eq!(
            text,
            "id,\"quote \"\"name\"\"\",\"comma,semi;tab\t\",lines,unicode,nothing,big,doc,raw,ratio,price\r\n\
             1,\"say \"\"hi\"\"\",\"a,b;c\td\",\"one\ntwo\r\nthree\",ñandú 🦀 <&>,,9007199254740993,\
             \"{\"\"b\"\":[1,2],\"\"a\"\":12345678901234567890123}\",00abff,NaN,12345678901234567890.50\r\n"
        );
    }

    #[test]
    fn null_is_an_empty_field_and_an_empty_string_is_quoted() {
        let text = csv(
            &options(),
            &["a", "b"],
            &[vec![Cell::Null, Cell::Text(String::new())]],
        );

        assert_eq!(text, "a,b\r\n,\"\"\r\n");
    }

    #[test]
    fn null_as_text_spells_null_and_quotes_the_text_null() {
        let options = ExportOptions {
            null_as_text: true,
            ..options()
        };

        let text = csv(
            &options,
            &["a", "b"],
            &[vec![Cell::Null, Cell::Text("NULL".into())]],
        );

        assert_eq!(text, "a,b\r\nNULL,\"NULL\"\r\n");
    }

    #[test]
    fn semicolon_delimiter_quotes_semicolons_but_not_commas() {
        let options = ExportOptions {
            delimiter: CsvDelimiter::Semicolon,
            ..options()
        };

        let text = csv(
            &options,
            &["a", "b"],
            &[vec![Cell::Text("1,5".into()), Cell::Text("x;y".into())]],
        );

        assert_eq!(text, "a;b\r\n1,5;\"x;y\"\r\n");
    }

    #[test]
    fn the_header_can_be_left_out() {
        let options = ExportOptions {
            include_header: false,
            ..options()
        };

        let text = csv(&options, &["a"], &[vec![Cell::Int(1)]]);

        assert_eq!(text, "1\r\n");
    }

    #[test]
    fn no_rows_is_only_the_header() {
        assert_eq!(csv(&options(), &["a", "b"], &[]), "a,b\r\n");
    }
}
