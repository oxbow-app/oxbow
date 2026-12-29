//! JSON: an array of objects, or objects one after another (JSON Lines, or a single object). The columns
//! are every key, in the order they first appear; a row without a key is `NULL` there.
//!
//! An array is read whole. JSON Lines is read twice, once for the keys and once for the rows, so a large file
//! never sits in memory.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use serde_json::Value;

use crate::domain::Cell;

use super::reader::{RowReader, column_names, text_cell};
use super::{ImportError, ImportOptions};

type Stream =
    serde_json::StreamDeserializer<'static, serde_json::de::IoRead<BufReader<File>>, Value>;

pub(super) struct JsonReader {
    /// The keys as found in the objects, to look values up.
    keys: Vec<String>,
    /// The same keys as column names (see `column_names`).
    columns: Vec<String>,
    rows: Rows,
    rows_read: u64,
    options: ImportOptions,
}

enum Rows {
    Array(std::vec::IntoIter<Value>),
    Lines(Box<Stream>),
}

pub(super) fn open(path: &Path, options: &ImportOptions) -> Result<JsonReader, ImportError> {
    let (keys, rows) = if starts_with_array(path)? {
        let values: Vec<Value> = serde_json::from_reader(open_text(path)?).map_err(invalid)?;
        (
            keys_of(values.iter().map(Ok))?,
            Rows::Array(values.into_iter()),
        )
    } else {
        let keys = keys_of(stream(path)?.map(|value| value.map_err(invalid)))?;
        (keys, Rows::Lines(Box::new(stream(path)?)))
    };
    if keys.is_empty() {
        return Err(ImportError::NoFileColumns);
    }
    Ok(JsonReader {
        columns: column_names(keys.iter().cloned()),
        keys,
        rows,
        rows_read: 0,
        options: options.clone(),
    })
}

impl RowReader for JsonReader {
    fn columns(&self) -> &[String] {
        &self.columns
    }

    fn next_row(&mut self) -> Result<Option<Vec<Cell>>, ImportError> {
        let value = match &mut self.rows {
            Rows::Array(values) => values.next(),
            Rows::Lines(stream) => stream.next().transpose().map_err(invalid)?,
        };
        let Some(value) = value else {
            return Ok(None);
        };
        let row = self.rows_read + 1;
        self.rows_read = row;
        let Value::Object(mut object) = value else {
            return Err(ImportError::NotAnObject { row });
        };
        let cells = self
            .keys
            .iter()
            .map(|key| {
                object
                    .remove(key)
                    .map_or(Cell::Null, |value| cell(value, &self.options))
            })
            .collect();
        Ok(Some(cells))
    }
}

fn cell(value: Value, options: &ImportOptions) -> Cell {
    match value {
        Value::Null => Cell::Null,
        Value::Bool(value) => Cell::Bool(value),
        Value::Number(number) => match number.as_i64() {
            Some(integer) => Cell::Int(integer),
            // Kept as written, so a big integer or a price loses no digit to a double.
            None => Cell::Decimal(number.to_string()),
        },
        Value::String(text) => text_cell(text, options),
        nested @ (Value::Array(_) | Value::Object(_)) => Cell::Json(nested.to_string()),
    }
}

/// Every key of the objects, in the order they first appear. A value that is not an object fails here
/// already, with its row.
fn keys_of<V: std::borrow::Borrow<Value>>(
    values: impl Iterator<Item = Result<V, ImportError>>,
) -> Result<Vec<String>, ImportError> {
    let mut keys = Vec::new();
    let mut seen = HashSet::new();
    for (index, value) in values.enumerate() {
        let value = value?;
        let Value::Object(object) = value.borrow() else {
            return Err(ImportError::NotAnObject {
                row: index as u64 + 1,
            });
        };
        for key in object.keys() {
            if seen.insert(key.clone()) {
                keys.push(key.clone());
            }
        }
    }
    Ok(keys)
}

fn stream(path: &Path) -> Result<Stream, ImportError> {
    Ok(serde_json::Deserializer::from_reader(open_text(path)?).into_iter())
}

/// The file, past a UTF-8 byte order mark if it has one.
fn open_text(path: &Path) -> Result<BufReader<File>, ImportError> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut bom = [0; 3];
    let read = read_up_to(&mut reader, &mut bom)?;
    if read == 3 && bom == [0xEF, 0xBB, 0xBF] {
        return Ok(reader);
    }
    Ok(BufReader::new(File::open(path)?))
}

/// Whether the first character after whitespace (and a byte order mark) is `[`.
fn starts_with_array(path: &Path) -> Result<bool, ImportError> {
    let reader = open_text(path)?;
    for byte in reader.bytes() {
        let byte = byte?;
        if !byte.is_ascii_whitespace() {
            return Ok(byte == b'[');
        }
    }
    Ok(false)
}

fn read_up_to(reader: &mut impl Read, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        let read = reader.read(&mut buffer[filled..])?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    Ok(filled)
}

fn invalid(error: serde_json::Error) -> ImportError {
    if error.is_io() {
        return ImportError::FileUnreadable {
            message: error.to_string(),
        };
    }
    ImportError::InvalidJson {
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::NamedTempFile;

    use super::*;

    fn read_all(contents: &str) -> Result<(Vec<String>, Vec<Vec<Cell>>), ImportError> {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(contents.as_bytes()).unwrap();
        let mut reader = open(file.path(), &ImportOptions::default())?;
        let mut rows = Vec::new();
        while let Some(row) = reader.next_row()? {
            rows.push(row);
        }
        Ok((reader.columns().to_vec(), rows))
    }

    #[test]
    fn an_array_of_objects_takes_every_key_in_order() {
        let (columns, rows) =
            read_all(r#"[{"id": 1, "name": "Ada"}, {"id": 2, "tags": ["x"]}]"#).unwrap();

        assert_eq!(columns, vec!["id", "name", "tags"]);
        assert_eq!(
            rows,
            vec![
                vec![Cell::Int(1), Cell::Text("Ada".into()), Cell::Null],
                vec![Cell::Int(2), Cell::Null, Cell::Json(r#"["x"]"#.into())],
            ]
        );
    }

    #[test]
    fn json_lines_read_one_object_per_line() {
        let (columns, rows) =
            read_all("{\"id\": 1, \"ok\": true}\n\n{\"id\": 2, \"ok\": null}\n").unwrap();

        assert_eq!(columns, vec!["id", "ok"]);
        assert_eq!(
            rows,
            vec![
                vec![Cell::Int(1), Cell::Bool(true)],
                vec![Cell::Int(2), Cell::Null]
            ]
        );
    }

    #[test]
    fn fractions_and_big_integers_keep_their_digits() {
        let (_, rows) = read_all(r#"[{"price": 19.99, "big": 18446744073709551615}]"#).unwrap();

        assert_eq!(
            rows,
            vec![vec![
                Cell::Decimal("19.99".into()),
                Cell::Decimal("18446744073709551615".into())
            ]]
        );
    }

    #[test]
    fn a_byte_order_mark_is_skipped() {
        let (columns, _) = read_all("\u{feff}[{\"id\": 1}]").unwrap();

        assert_eq!(columns, vec!["id"]);
    }

    #[test]
    fn a_value_that_is_not_an_object_reports_its_row() {
        assert_eq!(
            read_all(r#"[{"id": 1}, 2]"#).unwrap_err(),
            ImportError::NotAnObject { row: 2 }
        );
        assert_eq!(
            read_all("{\"id\": 1}\n[1]\n").unwrap_err(),
            ImportError::NotAnObject { row: 2 }
        );
    }

    #[test]
    fn broken_json_is_invalid() {
        assert!(matches!(
            read_all(r#"[{"id": 1}"#).unwrap_err(),
            ImportError::InvalidJson { .. }
        ));
    }

    #[test]
    fn objects_without_keys_have_no_columns() {
        assert_eq!(
            read_all("[{}, {}]").unwrap_err(),
            ImportError::NoFileColumns
        );
        assert_eq!(read_all("").unwrap_err(), ImportError::NoFileColumns);
    }
}
