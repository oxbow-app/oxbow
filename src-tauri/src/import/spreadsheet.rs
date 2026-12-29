//! Workbooks (`.xlsx`, `.xlsm`, `.xlsb`, `.xls`, `.ods`), one sheet at a time. Cells keep their type: Excel
//! stores every number as a double, so a whole number comes back as an integer; dates and times come back in
//! the ISO 8601 forms Oxbow shows. The sheet is read whole, as `calamine` does.

use std::path::Path;

use calamine::{Data, ExcelDateTime, Range, Reader, open_workbook_auto};

use crate::domain::Cell;

use super::reader::{RowReader, column_names, numbered_columns, text_cell};
use super::{ImportError, ImportOptions};

/// The largest whole number a double holds exactly (2^53).
const MAX_EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;

pub(super) struct SpreadsheetReader {
    range: Range<Data>,
    columns: Vec<String>,
    /// The sheet row (from 0) read next.
    next: usize,
    rows_read: u64,
    options: ImportOptions,
}

/// Opens the sheet the options name, or the first one, and reads its header. Also returns every sheet's
/// name and the name of the one opened.
pub(super) fn open(
    path: &Path,
    options: &ImportOptions,
) -> Result<(SpreadsheetReader, Vec<String>, String), ImportError> {
    let mut workbook = open_workbook_auto(path).map_err(|error| match error {
        calamine::Error::Io(error) => error.into(),
        other => ImportError::SpreadsheetUnreadable {
            message: other.to_string(),
        },
    })?;
    let sheets = workbook.sheet_names();
    let sheet = match &options.sheet {
        Some(sheet) if sheets.contains(sheet) => sheet.clone(),
        Some(sheet) => {
            return Err(ImportError::SheetNotFound {
                sheet: sheet.clone(),
            });
        }
        None => sheets.first().cloned().ok_or(ImportError::NoFileColumns)?,
    };
    let range =
        workbook
            .worksheet_range(&sheet)
            .map_err(|error| ImportError::SpreadsheetUnreadable {
                message: error.to_string(),
            })?;
    let (height, width) = range.get_size();
    if height == 0 || width == 0 {
        return Err(ImportError::NoFileColumns);
    }

    let (columns, next) = if options.header_row {
        let header = (0..width).map(|column| header_text(range.get((0, column))));
        (column_names(header), 1)
    } else {
        (numbered_columns(width), 0)
    };
    let reader = SpreadsheetReader {
        range,
        columns,
        next,
        rows_read: 0,
        options: options.clone(),
    };
    Ok((reader, sheets, sheet))
}

impl RowReader for SpreadsheetReader {
    fn columns(&self) -> &[String] {
        &self.columns
    }

    fn next_row(&mut self) -> Result<Option<Vec<Cell>>, ImportError> {
        let (height, width) = self.range.get_size();
        while self.next < height {
            let sheet_row = self.next;
            self.next += 1;
            let values: Vec<Option<&Data>> = (0..width)
                .map(|column| self.range.get((sheet_row, column)))
                .collect();
            if values
                .iter()
                .all(|value| value.is_none_or(|data| *data == Data::Empty))
            {
                continue;
            }
            let row = self.rows_read + 1;
            self.rows_read = row;
            let cells = values
                .into_iter()
                .zip(&self.columns)
                .map(|(value, column)| match value {
                    None => Ok(Cell::Null),
                    Some(data) => {
                        cell(data, &self.options).map_err(|error| ImportError::CellError {
                            row,
                            column: column.clone(),
                            error,
                        })
                    }
                })
                .collect::<Result<_, ImportError>>()?;
            return Ok(Some(cells));
        }
        Ok(None)
    }
}

/// A header cell as a column name; numbers and dates are written as the sheet shows them.
fn header_text(value: Option<&Data>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    match value {
        Data::String(text) | Data::DateTimeIso(text) | Data::DurationIso(text) => text.clone(),
        Data::Empty | Data::Error(_) => String::new(),
        other => match cell(other, &ImportOptions::default()) {
            Ok(Cell::Int(number)) => number.to_string(),
            Ok(Cell::Float(number)) => number.to_string(),
            Ok(Cell::Bool(value)) => value.to_string(),
            Ok(Cell::Date(text) | Cell::Time(text) | Cell::Timestamp(text) | Cell::Text(text)) => {
                text
            }
            _ => String::new(),
        },
    }
}

/// One sheet cell as a `Cell`, or the text of its error value (`#DIV/0!`).
fn cell(value: &Data, options: &ImportOptions) -> Result<Cell, String> {
    let cell = match value {
        Data::Empty => Cell::Null,
        Data::Int(number) => Cell::Int(*number),
        Data::Float(number) => number_cell(*number),
        Data::String(text) => text_cell(text.clone(), options),
        Data::Bool(value) => Cell::Bool(*value),
        Data::DateTime(date_time) => date_time_cell(date_time),
        Data::DateTimeIso(text) if text.contains('T') => Cell::Timestamp(text.clone()),
        Data::DateTimeIso(text) if text.contains(':') => Cell::Time(text.clone()),
        Data::DateTimeIso(text) => Cell::Date(text.clone()),
        Data::DurationIso(text) => Cell::Text(text.clone()),
        Data::Error(error) => return Err(error.to_string()),
    };
    Ok(cell)
}

fn number_cell(number: f64) -> Cell {
    if number.fract() == 0.0 && number.abs() < MAX_EXACT_INTEGER {
        // Exact: whole and within ±2^53, so it fits an i64 without rounding.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a whole number below 2^53 converts exactly"
        )]
        return Cell::Int(number as i64);
    }
    Cell::Float(number)
}

/// A date (midnight), a time (before the first day) or a timestamp. A duration (`[h]:mm:ss`) is text, since
/// it can pass 24 hours.
fn date_time_cell(value: &ExcelDateTime) -> Cell {
    if value.is_duration() {
        return Cell::Text(duration_text(value.as_f64()));
    }
    let (year, month, day, hour, minute, second, milli) = value.to_ymd_hms_milli();
    let time = if milli == 0 {
        format!("{hour:02}:{minute:02}:{second:02}")
    } else {
        format!("{hour:02}:{minute:02}:{second:02}.{milli:03}")
    };
    if value.as_f64() < 1.0 {
        return Cell::Time(time);
    }
    let date = format!("{year:04}-{month:02}-{day:02}");
    if hour == 0 && minute == 0 && second == 0 && milli == 0 {
        return Cell::Date(date);
    }
    Cell::Timestamp(format!("{date}T{time}"))
}

/// `h:mm:ss` from a fraction of days, rounded to the second.
fn duration_text(days: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a duration in seconds fits an i64 by many orders of magnitude"
    )]
    let total = (days * 86_400.0).round() as i64;
    let sign = if total < 0 { "-" } else { "" };
    let total = total.abs();
    format!(
        "{sign}{}:{:02}:{:02}",
        total / 3600,
        total / 60 % 60,
        total % 60
    )
}

#[cfg(test)]
mod tests {
    use calamine::{CellErrorType, ExcelDateTimeType};

    use super::*;

    fn date_time(serial: f64) -> Cell {
        date_time_cell(&ExcelDateTime::new(
            serial,
            ExcelDateTimeType::DateTime,
            false,
        ))
    }

    #[test]
    fn whole_numbers_are_integers_and_the_rest_floats() {
        assert_eq!(number_cell(42.0), Cell::Int(42));
        assert_eq!(number_cell(-7.0), Cell::Int(-7));
        assert_eq!(number_cell(1.5), Cell::Float(1.5));
        assert_eq!(number_cell(1e20), Cell::Float(1e20));
    }

    #[test]
    fn serial_dates_become_dates_times_and_timestamps() {
        assert_eq!(date_time(45943.0), Cell::Date("2025-10-13".into()));
        assert_eq!(
            date_time(45943.5),
            Cell::Timestamp("2025-10-13T12:00:00".into())
        );
        assert_eq!(date_time(0.75), Cell::Time("18:00:00".into()));
    }

    #[test]
    fn a_duration_is_text_in_hours() {
        let duration = ExcelDateTime::new(1.5, ExcelDateTimeType::TimeDelta, false);

        assert_eq!(date_time_cell(&duration), Cell::Text("36:00:00".into()));
    }

    #[test]
    fn an_error_cell_is_reported_with_its_text() {
        let error = cell(&Data::Error(CellErrorType::Div0), &ImportOptions::default());

        assert_eq!(error, Err("#DIV/0!".into()));
    }

    #[test]
    fn iso_dates_from_open_document_keep_their_kind() {
        let options = ImportOptions::default();
        let iso = |text: &str| cell(&Data::DateTimeIso(text.into()), &options).unwrap();

        assert_eq!(iso("2026-10-21"), Cell::Date("2026-10-21".into()));
        assert_eq!(
            iso("2026-10-21T10:00:00"),
            Cell::Timestamp("2026-10-21T10:00:00".into())
        );
        assert_eq!(iso("10:00:00"), Cell::Time("10:00:00".into()));
    }

    #[test]
    fn header_numbers_read_as_the_sheet_shows_them() {
        assert_eq!(header_text(Some(&Data::Float(2026.0))), "2026");
        assert_eq!(header_text(Some(&Data::String("name".into()))), "name");
        assert_eq!(header_text(None), "");
    }
}
