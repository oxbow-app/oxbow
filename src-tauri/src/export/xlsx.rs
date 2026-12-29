use rust_xlsxwriter::{Format, Workbook, XlsxError};

use crate::domain::{Cell, ColumnMeta};

use super::value::{cell_text, is_plain_number};
use super::{ExportError, ExportFormat, ExportOptions, ExportOutput, Exporter};

/// Rows an Excel sheet holds, header included.
pub const MAX_ROWS: u64 = 1_048_576;
/// Characters an Excel cell holds; longer text is cut to this.
pub const MAX_CELL_CHARS: usize = 32_767;
/// Digits an Excel number (a double) keeps; integers and decimals with more are written as text so no digit
/// is lost.
const MAX_EXACT_DIGITS: usize = 15;

/// An Excel workbook with one sheet, "Results", in constant-memory mode: each row goes to a temp file as it
/// arrives, so a long export does not grow in memory. The workbook is zipped into `out` in `finish`.
///
/// Values keep their type where Excel can hold it exactly: booleans are booleans, integers and decimals of
/// up to 15 significant digits and finite floats are numbers, everything else is text (bigger numbers,
/// `NaN`, dates and timestamps as ISO text, bytes as hex, JSON as the server's text). NULL is an empty cell,
/// or the text `NULL` with `null_as_text`. The header row is bold.
pub struct XlsxExporter {
    workbook: Workbook,
    include_header: bool,
    null_as_text: bool,
    header: Format,
    next_row: u32,
}

impl XlsxExporter {
    pub fn new(options: &ExportOptions) -> Self {
        Self {
            workbook: Workbook::new(),
            include_header: options.include_header,
            null_as_text: options.null_as_text,
            header: Format::new().set_bold(),
            next_row: 0,
        }
    }

    fn take_row(&mut self) -> Result<u32, ExportError> {
        if u64::from(self.next_row) >= MAX_ROWS {
            return Err(ExportError::TooManyRows {
                format: ExportFormat::Xlsx,
                limit: MAX_ROWS,
            });
        }
        let row = self.next_row;
        self.next_row += 1;
        Ok(row)
    }
}

fn xlsx_error(error: XlsxError) -> ExportError {
    match error {
        XlsxError::IoError(error) => error.into(),
        other => ExportError::WriteFailed {
            message: other.to_string(),
        },
    }
}

/// The text cut to what one cell holds.
fn cell_sized(text: &str) -> &str {
    match text.char_indices().nth(MAX_CELL_CHARS) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

/// Significant digits of a plain number's text (`-0012.500` has 3).
fn significant_digits(text: &str) -> usize {
    let mantissa = text.split(['e', 'E']).next().unwrap_or(text);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    digits.trim_start_matches('0').trim_end_matches('0').len()
}

/// The number Excel can hold exactly for this cell, if any.
fn exact_number(cell: &Cell) -> Option<f64> {
    match cell {
        Cell::Int(value) if value.unsigned_abs() < 10_u64.pow(MAX_EXACT_DIGITS as u32) => {
            // Exact: below 10^15, well inside f64's 2^53.
            Some(*value as f64)
        }
        Cell::Float(value) if value.is_finite() => Some(*value),
        Cell::Decimal(text)
            if is_plain_number(text) && significant_digits(text) <= MAX_EXACT_DIGITS =>
        {
            text.parse::<f64>().ok().filter(|value| value.is_finite())
        }
        _ => None,
    }
}

impl Exporter for XlsxExporter {
    fn begin(
        &mut self,
        _out: &mut ExportOutput,
        columns: &[ColumnMeta],
    ) -> Result<(), ExportError> {
        let sheet = self
            .workbook
            .add_worksheet_with_constant_memory()
            .map_err(xlsx_error)?;
        sheet.set_name("Results").map_err(xlsx_error)?;
        if !self.include_header {
            return Ok(());
        }
        let row = self.take_row()?;
        let sheet = self.workbook.worksheet_from_index(0).map_err(xlsx_error)?;
        for (col, column) in (0_u16..).zip(columns) {
            sheet
                .write_string_with_format(row, col, cell_sized(&column.name), &self.header)
                .map_err(xlsx_error)?;
        }
        Ok(())
    }

    fn row(&mut self, _out: &mut ExportOutput, cells: &[Cell]) -> Result<(), ExportError> {
        let row = self.take_row()?;
        let null_as_text = self.null_as_text;
        let sheet = self.workbook.worksheet_from_index(0).map_err(xlsx_error)?;
        for (col, cell) in (0_u16..).zip(cells) {
            if let Cell::Bool(value) = cell {
                sheet.write_boolean(row, col, *value).map_err(xlsx_error)?;
                continue;
            }
            if let Some(number) = exact_number(cell) {
                sheet.write_number(row, col, number).map_err(xlsx_error)?;
                continue;
            }
            let Some(text) = cell_text(cell) else {
                if null_as_text {
                    sheet.write_string(row, col, "NULL").map_err(xlsx_error)?;
                }
                continue;
            };
            sheet
                .write_string(row, col, cell_sized(&text))
                .map_err(xlsx_error)?;
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut ExportOutput) -> Result<(), ExportError> {
        if self.workbook.worksheets().is_empty() {
            self.begin(out, &[])?;
        }
        self.workbook.save_to_writer(out).map_err(xlsx_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::samples::{columns, export, options, tricky_columns, tricky_row};

    #[test]
    fn writes_a_zip_archive() {
        let out = export(
            &mut XlsxExporter::new(&options()),
            &tricky_columns(),
            &[tricky_row()],
        )
        .unwrap();

        assert_eq!(&out[..4], b"PK\x03\x04", "an .xlsx file is a zip archive");
    }

    #[test]
    fn integers_up_to_fifteen_digits_and_short_decimals_are_numbers() {
        assert_eq!(
            exact_number(&Cell::Int(999_999_999_999_999)),
            Some(999_999_999_999_999.0)
        );
        assert_eq!(exact_number(&Cell::Int(1_000_000_000_000_000)), None);
        assert_eq!(
            exact_number(&Cell::Decimal("-0012.500".into())),
            Some(-12.5)
        );
        assert_eq!(
            exact_number(&Cell::Decimal("12345678901234567890.50".into())),
            None
        );
        assert_eq!(exact_number(&Cell::Decimal("NaN".into())), None);
        assert_eq!(exact_number(&Cell::Float(f64::NAN)), None);
        assert_eq!(exact_number(&Cell::Text("12".into())), None);
    }

    #[test]
    fn long_text_is_cut_to_what_a_cell_holds() {
        let long = "ñ".repeat(MAX_CELL_CHARS + 10);

        assert_eq!(cell_sized(&long).chars().count(), MAX_CELL_CHARS);
        assert_eq!(cell_sized("short"), "short");
    }

    #[test]
    fn rows_past_the_sheet_limit_are_rejected() {
        let mut exporter = XlsxExporter::new(&options());
        exporter.next_row = u32::try_from(MAX_ROWS).unwrap();

        let result = exporter.row(&mut Vec::new(), &[Cell::Int(1)]);

        assert!(matches!(result, Err(ExportError::TooManyRows { .. })));
    }

    #[test]
    fn an_export_with_no_columns_is_still_a_workbook() {
        let mut out: Vec<u8> = Vec::new();
        let mut exporter = XlsxExporter::new(&options());

        exporter.finish(&mut out).unwrap();

        assert_eq!(&out[..2], b"PK");
    }

    /// The parts are deflated, so only the part names are visible here; the integration tests unzip the
    /// workbook and read the cells back.
    #[test]
    fn the_workbook_has_a_worksheet_part() {
        let out = export(
            &mut XlsxExporter::new(&options()),
            &columns(&["name", "n"]),
            &[vec![Cell::Text("a<b".into()), Cell::Int(42)]],
        )
        .unwrap();

        assert!(out.windows(19).any(|part| part == b"xl/worksheets/sheet"));
    }
}
