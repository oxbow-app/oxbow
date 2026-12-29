use crate::domain::{Cell, ColumnMeta};

use super::json::object_keys;
use super::json_value::push_json_value;
use super::{ExportError, ExportOptions, ExportOutput, Exporter};

/// JSON Lines: one compact object per row, each line ended by LF. Values follow `json_value`, keys follow
/// the JSON exporter. A line never holds a raw newline (strings escape them).
pub struct JsonLinesExporter {
    decimals_as_numbers: bool,
    keys: Vec<String>,
}

impl JsonLinesExporter {
    pub fn new(options: &ExportOptions) -> Self {
        Self {
            decimals_as_numbers: options.decimals_as_numbers,
            keys: Vec::new(),
        }
    }
}

impl Exporter for JsonLinesExporter {
    fn begin(
        &mut self,
        _out: &mut ExportOutput,
        columns: &[ColumnMeta],
    ) -> Result<(), ExportError> {
        self.keys = object_keys(columns);
        Ok(())
    }

    fn row(&mut self, out: &mut ExportOutput, row: &[Cell]) -> Result<(), ExportError> {
        let mut line = String::from("{");
        for (index, (key, cell)) in self.keys.iter().zip(row).enumerate() {
            if index > 0 {
                line.push(',');
            }
            line.push_str(key);
            line.push(':');
            push_json_value(&mut line, cell, self.decimals_as_numbers);
        }
        line.push_str("}\n");
        out.write_all(line.as_bytes())?;
        Ok(())
    }

    fn finish(&mut self, _out: &mut ExportOutput) -> Result<(), ExportError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::export::samples::{columns, export_text, options, tricky_columns, tricky_row};

    #[test]
    fn each_row_is_one_line_that_parses_on_its_own() {
        let text = export_text(
            &mut JsonLinesExporter::new(&options()),
            &tricky_columns(),
            &[tricky_row(), tricky_row()],
        );

        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["lines"], json!("one\ntwo\r\nthree"));
        assert_eq!(first["nothing"], Value::Null);
        assert_eq!(first["big"], json!("9007199254740993"));
        assert_eq!(first["doc"]["b"], json!([1, 2]));
        assert_eq!(first["raw"], json!("00abff"));
    }

    #[test]
    fn lines_are_compact() {
        let text = export_text(
            &mut JsonLinesExporter::new(&options()),
            &columns(&["a", "b"]),
            &[vec![Cell::Int(1), Cell::Bool(true)]],
        );

        assert_eq!(text, "{\"a\":1,\"b\":true}\n");
    }

    #[test]
    fn no_rows_is_empty() {
        let text = export_text(
            &mut JsonLinesExporter::new(&options()),
            &columns(&["a"]),
            &[],
        );

        assert_eq!(text, "");
    }
}
