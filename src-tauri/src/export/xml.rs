use crate::domain::{Cell, ColumnMeta};

use super::value::cell_text;
use super::{ExportError, ExportOptions, ExportOutput, Exporter};

/// XML 1.0 in UTF-8, one `<row>` per row and one `<field>` per column, named by attribute so any column name
/// works (an element name could not hold spaces or start with a digit):
///
/// ```xml
/// <?xml version="1.0" encoding="UTF-8"?>
/// <rows>
///   <row>
///     <field name="id">1</field>
///     <field name="note" null="true"/>
///   </row>
/// </rows>
/// ```
///
/// Values are their text (bytes in hex, arrays as `{...}`). `&`, `<`, `>` and `"` are escaped, CR is written
/// `&#13;` so parsers keep it, and characters XML 1.0 cannot hold at all (control characters other than tab,
/// LF and CR) are replaced with U+FFFD.
pub struct XmlExporter {
    /// The `<field name="...">` openings, escaped once.
    openings: Vec<String>,
}

impl XmlExporter {
    pub fn new(_options: &ExportOptions) -> Self {
        Self {
            openings: Vec::new(),
        }
    }
}

fn escape_xml(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\r' => escaped.push_str("&#13;"),
            '\t' | '\n' => escaped.push(c),
            c if is_xml_char(c) => escaped.push(c),
            _ => escaped.push(char::REPLACEMENT_CHARACTER),
        }
    }
    escaped
}

/// XML 1.0's `Char` production (tab, LF and CR are handled by the caller).
fn is_xml_char(c: char) -> bool {
    matches!(c, '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

impl Exporter for XmlExporter {
    fn begin(&mut self, out: &mut ExportOutput, columns: &[ColumnMeta]) -> Result<(), ExportError> {
        self.openings = columns
            .iter()
            .map(|column| format!("    <field name=\"{}\"", escape_xml(&column.name)))
            .collect();
        out.write_all(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rows>\n")?;
        Ok(())
    }

    fn row(&mut self, out: &mut ExportOutput, row: &[Cell]) -> Result<(), ExportError> {
        let mut text = String::from("  <row>\n");
        for (opening, cell) in self.openings.iter().zip(row) {
            text.push_str(opening);
            match cell_text(cell) {
                None => text.push_str(" null=\"true\"/>\n"),
                Some(value) => {
                    text.push('>');
                    text.push_str(&escape_xml(&value));
                    text.push_str("</field>\n");
                }
            }
        }
        text.push_str("  </row>\n");
        out.write_all(text.as_bytes())?;
        Ok(())
    }

    fn finish(&mut self, out: &mut ExportOutput) -> Result<(), ExportError> {
        out.write_all(b"</rows>\n")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::samples::{columns, export_text, options, tricky_columns, tricky_row};

    #[test]
    fn tricky_values_are_escaped_and_null_is_an_attribute() {
        let text = export_text(
            &mut XmlExporter::new(&options()),
            &tricky_columns(),
            &[tricky_row()],
        );

        assert_eq!(
            text,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rows>\n  <row>\n\
             \x20   <field name=\"id\">1</field>\n\
             \x20   <field name=\"quote &quot;name&quot;\">say &quot;hi&quot;</field>\n\
             \x20   <field name=\"comma,semi;tab\t\">a,b;c\td</field>\n\
             \x20   <field name=\"lines\">one\ntwo&#13;\nthree</field>\n\
             \x20   <field name=\"unicode\">ñandú 🦀 &lt;&amp;&gt;</field>\n\
             \x20   <field name=\"nothing\" null=\"true\"/>\n\
             \x20   <field name=\"big\">9007199254740993</field>\n\
             \x20   <field name=\"doc\">{&quot;b&quot;:[1,2],&quot;a&quot;:12345678901234567890123}</field>\n\
             \x20   <field name=\"raw\">00abff</field>\n\
             \x20   <field name=\"ratio\">NaN</field>\n\
             \x20   <field name=\"price\">12345678901234567890.50</field>\n\
             \x20 </row>\n</rows>\n"
        );
    }

    #[test]
    fn characters_xml_cannot_hold_are_replaced() {
        let text = export_text(
            &mut XmlExporter::new(&options()),
            &columns(&["a"]),
            &[vec![Cell::Text("a\u{1}b\u{FFFF}c".into())]],
        );

        assert!(text.contains(">a\u{FFFD}b\u{FFFD}c</field>"));
    }

    #[test]
    fn no_rows_is_an_empty_root() {
        let text = export_text(&mut XmlExporter::new(&options()), &columns(&["a"]), &[]);

        assert_eq!(
            text,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rows>\n</rows>\n"
        );
    }
}
