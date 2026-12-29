use crate::domain::{Cell, ColumnMeta};

use super::json_value::{push_json_string, push_json_value};
use super::value::unique_names;
use super::{ExportError, ExportOptions, ExportOutput, Exporter};

/// One pretty-printed JSON array with an object per row, keys in column order (repeated column names get a
/// `_2` suffix). Values follow `json_value`.
pub struct JsonExporter {
    decimals_as_numbers: bool,
    /// The keys, already quoted and escaped.
    keys: Vec<String>,
    rows: u64,
}

impl JsonExporter {
    pub fn new(options: &ExportOptions) -> Self {
        Self {
            decimals_as_numbers: options.decimals_as_numbers,
            keys: Vec::new(),
            rows: 0,
        }
    }
}

/// The quoted keys of an object per row, for JSON and JSON Lines.
pub fn object_keys(columns: &[ColumnMeta]) -> Vec<String> {
    unique_names(columns.iter().map(|column| column.name.as_str()))
        .iter()
        .map(|name| {
            let mut key = String::new();
            push_json_string(&mut key, name);
            key
        })
        .collect()
}

impl Exporter for JsonExporter {
    fn begin(&mut self, out: &mut ExportOutput, columns: &[ColumnMeta]) -> Result<(), ExportError> {
        self.keys = object_keys(columns);
        out.write_all(b"[")?;
        Ok(())
    }

    fn row(&mut self, out: &mut ExportOutput, row: &[Cell]) -> Result<(), ExportError> {
        let mut text = String::from(if self.rows == 0 { "\n  {" } else { ",\n  {" });
        for (index, (key, cell)) in self.keys.iter().zip(row).enumerate() {
            text.push_str(if index == 0 { "\n    " } else { ",\n    " });
            text.push_str(key);
            text.push_str(": ");
            push_json_value(&mut text, cell, self.decimals_as_numbers);
        }
        text.push_str(if self.keys.is_empty() { "}" } else { "\n  }" });
        out.write_all(text.as_bytes())?;
        self.rows += 1;
        Ok(())
    }

    fn finish(&mut self, out: &mut ExportOutput) -> Result<(), ExportError> {
        out.write_all(if self.rows == 0 { b"]\n" } else { b"\n]\n" })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::export::samples::{columns, export_text, options, tricky_columns, tricky_row};

    #[test]
    fn tricky_values_parse_back_with_their_types() {
        let text = export_text(
            &mut JsonExporter::new(&options()),
            &tricky_columns(),
            &[tricky_row()],
        );

        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            parsed,
            json!([{
                "id": 1,
                "quote \"name\"": "say \"hi\"",
                "comma,semi;tab\t": "a,b;c\td",
                "lines": "one\ntwo\r\nthree",
                "unicode": "ñandú 🦀 <&>",
                "nothing": null,
                "big": "9007199254740993",
                "doc": { "b": [1, 2], "a": 12345678901234567890123.0 },
                "raw": "00abff",
                "ratio": "NaN",
                "price": "12345678901234567890.50",
            }])
        );
        assert!(
            text.contains(r#""a":12345678901234567890123}"#),
            "the embedded JSON keeps every digit: {text}"
        );
    }

    #[test]
    fn rows_are_pretty_printed() {
        let text = export_text(
            &mut JsonExporter::new(&options()),
            &columns(&["a", "b"]),
            &[
                vec![Cell::Int(1), Cell::Text("x".into())],
                vec![Cell::Int(2), Cell::Null],
            ],
        );

        assert_eq!(
            text,
            "[\n  {\n    \"a\": 1,\n    \"b\": \"x\"\n  },\n  {\n    \"a\": 2,\n    \"b\": null\n  }\n]\n"
        );
    }

    #[test]
    fn no_rows_is_an_empty_array() {
        let text = export_text(&mut JsonExporter::new(&options()), &columns(&["a"]), &[]);

        assert_eq!(text, "[]\n");
    }

    #[test]
    fn repeated_column_names_stay_apart() {
        let text = export_text(
            &mut JsonExporter::new(&options()),
            &columns(&["a", "a"]),
            &[vec![Cell::Int(1), Cell::Int(2)]],
        );

        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed, json!([{ "a": 1, "a_2": 2 }]));
    }
}
