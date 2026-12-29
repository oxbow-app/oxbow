use crate::domain::{Cell, ColumnMeta};

use super::delimited::Delimited;
use super::{ExportError, ExportOptions, ExportOutput, Exporter};

/// Tab-separated values with LF line ends, quoted like the grid's copy (and the way spreadsheets read it
/// back): a field with a tab, a newline or a double quote is wrapped in quotes with quotes doubled.
pub struct TsvExporter {
    record: Delimited,
}

impl TsvExporter {
    pub fn new(options: &ExportOptions) -> Self {
        Self {
            record: Delimited {
                delimiter: '\t',
                line_end: "\n",
                include_header: options.include_header,
                null_text: options.null_as_text.then_some("NULL"),
                byte_order_mark: options.byte_order_mark,
            },
        }
    }
}

impl Exporter for TsvExporter {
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
    use crate::export::samples::{export_text, options, tricky_columns, tricky_row};

    #[test]
    fn tricky_values_are_tab_separated_and_quoted_when_needed() {
        let text = export_text(
            &mut TsvExporter::new(&options()),
            &tricky_columns(),
            &[tricky_row()],
        );

        assert_eq!(
            text,
            "id\t\"quote \"\"name\"\"\"\t\"comma,semi;tab\t\"\tlines\tunicode\tnothing\tbig\tdoc\traw\tratio\tprice\n\
             1\t\"say \"\"hi\"\"\"\t\"a,b;c\td\"\t\"one\ntwo\r\nthree\"\tñandú 🦀 <&>\t\t9007199254740993\t\
             \"{\"\"b\"\":[1,2],\"\"a\"\":12345678901234567890123}\"\t00abff\tNaN\t12345678901234567890.50\n"
        );
    }
}
