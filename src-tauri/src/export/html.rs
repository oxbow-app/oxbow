use crate::domain::{Cell, ColumnMeta};

use super::value::cell_text_or;
use super::{ExportError, ExportOptions, ExportOutput, Exporter};

/// A minimal HTML document with one `<table>`: a `<thead>` with the column names and a `<tbody>` row per
/// result row. It declares UTF-8, so a saved file opens with the right characters. `&`, `<`, `>` and `"` are
/// escaped; line breaks stay in the text (a browser shows them as spaces). NULL is an empty cell, or `NULL`
/// with `null_as_text`.
pub struct HtmlExporter {
    null_text: &'static str,
}

impl HtmlExporter {
    pub fn new(options: &ExportOptions) -> Self {
        Self {
            null_text: if options.null_as_text { "NULL" } else { "" },
        }
    }
}

const DOCUMENT_START: &str = "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
                              <title>Export</title>\n</head>\n<body>\n<table>\n";
const DOCUMENT_END: &str = "</tbody>\n</table>\n</body>\n</html>\n";

pub fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            c => escaped.push(c),
        }
    }
    escaped
}

impl Exporter for HtmlExporter {
    fn begin(&mut self, out: &mut ExportOutput, columns: &[ColumnMeta]) -> Result<(), ExportError> {
        let mut head = String::from(DOCUMENT_START);
        head.push_str("<thead>\n<tr>");
        for column in columns {
            head.push_str("<th>");
            head.push_str(&escape_html(&column.name));
            head.push_str("</th>");
        }
        head.push_str("</tr>\n</thead>\n<tbody>\n");
        out.write_all(head.as_bytes())?;
        Ok(())
    }

    fn row(&mut self, out: &mut ExportOutput, row: &[Cell]) -> Result<(), ExportError> {
        let mut line = String::from("<tr>");
        for cell in row {
            line.push_str("<td>");
            line.push_str(&escape_html(&cell_text_or(cell, self.null_text)));
            line.push_str("</td>");
        }
        line.push_str("</tr>\n");
        out.write_all(line.as_bytes())?;
        Ok(())
    }

    fn finish(&mut self, out: &mut ExportOutput) -> Result<(), ExportError> {
        out.write_all(DOCUMENT_END.as_bytes())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::samples::{columns, export_text, options, tricky_columns, tricky_row};

    #[test]
    fn tricky_values_are_escaped_inside_the_table() {
        let text = export_text(
            &mut HtmlExporter::new(&options()),
            &tricky_columns(),
            &[tricky_row()],
        );

        assert!(text.starts_with("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">"));
        assert!(text.contains("<th>quote &quot;name&quot;</th>"));
        assert!(text.contains(
            "<tr><td>1</td><td>say &quot;hi&quot;</td><td>a,b;c\td</td><td>one\ntwo\r\nthree</td>\
             <td>ñandú 🦀 &lt;&amp;&gt;</td><td></td><td>9007199254740993</td>\
             <td>{&quot;b&quot;:[1,2],&quot;a&quot;:12345678901234567890123}</td><td>00abff</td>\
             <td>NaN</td><td>12345678901234567890.50</td></tr>\n"
        ));
        assert!(text.ends_with("</tbody>\n</table>\n</body>\n</html>\n"));
    }

    #[test]
    fn no_rows_is_a_table_with_only_its_header() {
        let text = export_text(&mut HtmlExporter::new(&options()), &columns(&["a"]), &[]);

        assert!(text.contains("<thead>\n<tr><th>a</th></tr>\n</thead>\n<tbody>\n</tbody>"));
    }

    #[test]
    fn null_as_text_spells_null() {
        let options = ExportOptions {
            null_as_text: true,
            ..options()
        };

        let text = export_text(
            &mut HtmlExporter::new(&options),
            &columns(&["a"]),
            &[vec![Cell::Null]],
        );

        assert!(text.contains("<tr><td>NULL</td></tr>"));
    }
}
