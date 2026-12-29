//! Tricky values every format's tests export: quotes, delimiters, newlines, unicode, NULL, big integers,
//! JSON, bytes, non-finite floats.

use crate::domain::{Cell, ColumnMeta};

use super::{ExportError, ExportOptions, Exporter};

pub fn column(name: &str) -> ColumnMeta {
    ColumnMeta {
        name: name.into(),
        type_name: "text".into(),
        nullable: None,
        is_primary_key: false,
        source: None,
    }
}

pub fn columns(names: &[&str]) -> Vec<ColumnMeta> {
    names.iter().map(|name| column(name)).collect()
}

/// Runs an exporter over `rows` and returns what it wrote.
pub fn export(
    exporter: &mut dyn Exporter,
    columns: &[ColumnMeta],
    rows: &[Vec<Cell>],
) -> Result<Vec<u8>, ExportError> {
    let mut out: Vec<u8> = Vec::new();
    exporter.begin(&mut out, columns)?;
    for row in rows {
        exporter.row(&mut out, row)?;
    }
    exporter.finish(&mut out)?;
    Ok(out)
}

pub fn export_text(
    exporter: &mut dyn Exporter,
    columns: &[ColumnMeta],
    rows: &[Vec<Cell>],
) -> String {
    String::from_utf8(export(exporter, columns, rows).expect("the export succeeds"))
        .expect("text formats write UTF-8")
}

pub fn options() -> ExportOptions {
    ExportOptions::default()
}

/// One column per tricky value, with names that are tricky too.
pub fn tricky_columns() -> Vec<ColumnMeta> {
    columns(&[
        "id",
        "quote \"name\"",
        "comma,semi;tab\t",
        "lines",
        "unicode",
        "nothing",
        "big",
        "doc",
        "raw",
        "ratio",
        "price",
    ])
}

pub fn tricky_row() -> Vec<Cell> {
    vec![
        Cell::Int(1),
        Cell::Text("say \"hi\"".into()),
        Cell::Text("a,b;c\td".into()),
        Cell::Text("one\ntwo\r\nthree".into()),
        Cell::Text("ñandú 🦀 <&>".into()),
        Cell::Null,
        Cell::Int(9_007_199_254_740_993),
        Cell::Json(r#"{"b":[1,2],"a":12345678901234567890123}"#.into()),
        Cell::Bytes(vec![0x00, 0xab, 0xff]),
        Cell::Float(f64::NAN),
        Cell::Decimal("12345678901234567890.50".into()),
    ]
}
