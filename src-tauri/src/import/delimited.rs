//! CSV and TSV. Quoted fields may hold the separator, quotes (doubled) and line breaks; a byte order mark is
//! skipped; blank lines are skipped. A file that is not UTF-8 is decoded as it is read.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use csv::{ByteRecord, ErrorKind, ReaderBuilder};
use encoding_rs::{Decoder, UTF_16LE, WINDOWS_1252};

use crate::domain::Cell;

use super::decoding_reader::DecodingReader;
use super::reader::{RowReader, column_names, numbered_columns, text_cell};
use super::{ImportError, ImportOptions, Separator, TextEncoding};

/// How much of the file encoding and separator detection look at.
const SAMPLE_BYTES: u64 = 64 * 1024;
/// How many records of the sample separator detection compares.
const SAMPLE_RECORDS: usize = 20;

/// The file's bytes as UTF-8: as they are for a UTF-8 file, decoded for any other.
type Utf8Source = Box<dyn Read + Send>;

pub(super) struct DelimitedReader {
    reader: csv::Reader<Utf8Source>,
    columns: Vec<String>,
    /// A first row read to count the columns of a file without a header, handed out before the rest.
    first_row: Option<ByteRecord>,
    record: ByteRecord,
    rows_read: u64,
    options: ImportOptions,
}

/// A CSV or TSV file opened for reading, with the separator and encoding in use.
pub(super) struct OpenedDelimited {
    pub reader: DelimitedReader,
    pub separator: Separator,
    pub encoding: TextEncoding,
}

/// Opens `path` with `separator` and `encoding`, or the ones detected from the start of the file, and reads
/// the header.
pub(super) fn open(
    path: &Path,
    separator: Option<Separator>,
    options: &ImportOptions,
) -> Result<OpenedDelimited, ImportError> {
    let mut sample = Vec::new();
    File::open(path)?
        .take(SAMPLE_BYTES)
        .read_to_end(&mut sample)?;
    let encoding = options.encoding.unwrap_or_else(|| detect_encoding(&sample));
    let separator = match separator {
        Some(separator) => separator,
        None => detect_separator(&utf8_sample(sample, encoding)?),
    };
    let mut reader = ReaderBuilder::new()
        .delimiter(separator.as_byte())
        .has_headers(false)
        .flexible(true)
        .from_reader(utf8_source(BufReader::new(File::open(path)?), encoding));

    let mut first = ByteRecord::new();
    let has_first = reader
        .read_byte_record(&mut first)
        .map_err(|error| read_error(error, 1))?;
    if !has_first || is_blank(&first) {
        return Err(ImportError::NoFileColumns);
    }

    let (columns, first_row) = if options.header_row {
        let names = first
            .iter()
            .map(|field| String::from_utf8_lossy(field).into_owned());
        (column_names(names), None)
    } else {
        (numbered_columns(first.len()), Some(first))
    };
    let reader = DelimitedReader {
        reader,
        columns,
        first_row,
        record: ByteRecord::new(),
        rows_read: 0,
        options: options.clone(),
    };
    Ok(OpenedDelimited {
        reader,
        separator,
        encoding,
    })
}

impl RowReader for DelimitedReader {
    fn columns(&self) -> &[String] {
        &self.columns
    }

    fn next_row(&mut self) -> Result<Option<Vec<Cell>>, ImportError> {
        loop {
            let row = self.rows_read + 1;
            if let Some(first) = self.first_row.take() {
                self.record = first;
            } else {
                let more = self
                    .reader
                    .read_byte_record(&mut self.record)
                    .map_err(|error| read_error(error, row))?;
                if !more {
                    return Ok(None);
                }
            }
            if is_blank(&self.record) {
                continue;
            }
            self.rows_read = row;
            if self.record.len() != self.columns.len() {
                return Err(ImportError::WrongValueCount {
                    row,
                    expected: self.columns.len(),
                    found: self.record.len(),
                });
            }
            let cells = self
                .record
                .iter()
                .map(|field| {
                    let text =
                        std::str::from_utf8(field).map_err(|_| ImportError::NotUtf8 { row })?;
                    Ok(text_cell(text.to_owned(), &self.options))
                })
                .collect::<Result<_, ImportError>>()?;
            return Ok(Some(cells));
        }
    }
}

/// A line with nothing on it reads as one empty field; it is not a row.
fn is_blank(record: &ByteRecord) -> bool {
    record.len() == 1 && record[0].is_empty()
}

fn read_error(error: csv::Error, row: u64) -> ImportError {
    match error.kind() {
        ErrorKind::Io(_) => ImportError::FileUnreadable {
            message: error.to_string(),
        },
        ErrorKind::Utf8 { .. } => ImportError::NotUtf8 { row },
        _ => ImportError::MalformedRow {
            row,
            message: error.to_string(),
        },
    }
}

/// UTF-16 when the file starts with its byte order mark; UTF-8 when the sample is valid UTF-8 (a character
/// cut at the end of the sample still counts); Windows-1252 otherwise, since any byte is valid in it.
fn detect_encoding(sample: &[u8]) -> TextEncoding {
    if sample.starts_with(&[0xFF, 0xFE]) || sample.starts_with(&[0xFE, 0xFF]) {
        return TextEncoding::Utf16;
    }
    match std::str::from_utf8(sample) {
        Ok(_) => TextEncoding::Utf8,
        Err(error) if error.error_len().is_none() => TextEncoding::Utf8,
        Err(_) => TextEncoding::Windows1252,
    }
}

/// The decoder for `encoding`, or `None` for UTF-8, which is read as it is so that bytes that are not UTF-8
/// report their row.
fn decoder_for(encoding: TextEncoding) -> Option<Decoder> {
    match encoding {
        TextEncoding::Utf8 => None,
        TextEncoding::Utf16 => Some(UTF_16LE.new_decoder()),
        TextEncoding::Windows1252 => Some(WINDOWS_1252.new_decoder()),
    }
}

fn utf8_source(file: impl Read + Send + 'static, encoding: TextEncoding) -> Utf8Source {
    match decoder_for(encoding) {
        Some(decoder) => Box::new(DecodingReader::new(file, decoder)),
        None => Box::new(file),
    }
}

fn utf8_sample(sample: Vec<u8>, encoding: TextEncoding) -> Result<Vec<u8>, ImportError> {
    let Some(decoder) = decoder_for(encoding) else {
        return Ok(sample);
    };
    let mut decoded = Vec::new();
    DecodingReader::new(sample.as_slice(), decoder).read_to_end(&mut decoded)?;
    Ok(decoded)
}

/// The separator that splits the first lines of `sample` into the same number of fields, the most fields
/// winning; a comma when none does.
fn detect_separator(sample: &[u8]) -> Separator {
    let best = Separator::ALL
        .into_iter()
        .filter_map(|separator| {
            consistent_field_count(sample, separator).map(|count| (separator, count))
        })
        .filter(|(_, count)| *count > 1)
        // The first of equals wins, so the comma beats a tie.
        .fold(
            None,
            |best: Option<(Separator, usize)>, candidate| match best {
                Some(best) if best.1 >= candidate.1 => Some(best),
                _ => Some(candidate),
            },
        );
    best.map_or(Separator::Comma, |(separator, _)| separator)
}

/// The field count every sampled record has with `separator`, or `None` when they differ. The sample may
/// end mid-record, so a read error ends the sample instead of failing it.
fn consistent_field_count(sample: &[u8], separator: Separator) -> Option<usize> {
    let mut reader = ReaderBuilder::new()
        .delimiter(separator.as_byte())
        .has_headers(false)
        .flexible(true)
        .from_reader(sample);
    let mut counts = reader
        .byte_records()
        .map_while(Result::ok)
        .filter(|record| !is_blank(record))
        .take(SAMPLE_RECORDS)
        .map(|record| record.len());
    let first = counts.next()?;
    counts.all(|count| count == first).then_some(first)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::NamedTempFile;

    use super::*;

    fn file(contents: &[u8]) -> NamedTempFile {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(contents).unwrap();
        file
    }

    /// The column names, the rows and the separator used.
    type FileRead = (Vec<String>, Vec<Vec<Cell>>, Separator);

    fn opened(contents: &[u8], options: &ImportOptions) -> OpenedDelimited {
        let file = file(contents);
        open(file.path(), None, options).unwrap()
    }

    fn read_rows(mut reader: DelimitedReader) -> Vec<Vec<Cell>> {
        let mut rows = Vec::new();
        while let Some(row) = reader.next_row().unwrap() {
            rows.push(row);
        }
        rows
    }

    fn read_all(
        contents: &[u8],
        separator: Option<Separator>,
        options: &ImportOptions,
    ) -> Result<FileRead, ImportError> {
        let file = file(contents);
        let OpenedDelimited {
            mut reader,
            separator,
            ..
        } = open(file.path(), separator, options)?;
        let mut rows = Vec::new();
        while let Some(row) = reader.next_row()? {
            rows.push(row);
        }
        Ok((reader.columns().to_vec(), rows, separator))
    }

    fn text(value: &str) -> Cell {
        Cell::Text(value.into())
    }

    #[test]
    fn reads_the_header_and_the_rows() {
        let (columns, rows, _) = read_all(
            b"id,name\n1,Ada\n2,Grace\n",
            None,
            &ImportOptions::default(),
        )
        .unwrap();

        assert_eq!(columns, vec!["id", "name"]);
        assert_eq!(
            rows,
            vec![vec![text("1"), text("Ada")], vec![text("2"), text("Grace")]]
        );
    }

    #[test]
    fn quoted_fields_keep_separators_quotes_and_line_breaks() {
        let (_, rows, _) = read_all(
            b"name,note\r\n\"Lovelace, Ada\",\"said \"\"hi\"\"\nthen left\"\r\n",
            None,
            &ImportOptions::default(),
        )
        .unwrap();

        assert_eq!(
            rows,
            vec![vec![text("Lovelace, Ada"), text("said \"hi\"\nthen left")]]
        );
    }

    #[test]
    fn the_byte_order_mark_is_not_part_of_the_first_name() {
        let (columns, _, _) = read_all(
            b"\xEF\xBB\xBFid,name\n1,a\n",
            None,
            &ImportOptions::default(),
        )
        .unwrap();

        assert_eq!(columns, vec!["id", "name"]);
    }

    #[test]
    fn blank_lines_are_skipped() {
        let (_, rows, _) = read_all(b"id\n1\n\n2\n\n", None, &ImportOptions::default()).unwrap();

        assert_eq!(rows, vec![vec![text("1")], vec![text("2")]]);
    }

    #[test]
    fn empty_fields_are_null_unless_asked_otherwise() {
        let (_, rows, _) = read_all(b"a,b\n,x\n", None, &ImportOptions::default()).unwrap();
        assert_eq!(rows, vec![vec![Cell::Null, text("x")]]);

        let keep = ImportOptions {
            empty_as_null: false,
            ..ImportOptions::default()
        };
        let (_, rows, _) = read_all(b"a,b\n,x\n", None, &keep).unwrap();
        assert_eq!(rows, vec![vec![text(""), text("x")]]);
    }

    #[test]
    fn without_a_header_the_first_line_is_data() {
        let options = ImportOptions {
            header_row: false,
            ..ImportOptions::default()
        };
        let (columns, rows, _) = read_all(b"1,Ada\n2,Grace\n", None, &options).unwrap();

        assert_eq!(columns, vec!["column_1", "column_2"]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], vec![text("1"), text("Ada")]);
    }

    #[test]
    fn detects_semicolons_tabs_and_pipes() {
        let detect = |contents: &[u8]| {
            read_all(contents, None, &ImportOptions::default())
                .unwrap()
                .2
        };

        assert_eq!(detect(b"a;b;c\n1,5;2;3\n"), Separator::Semicolon);
        assert_eq!(detect(b"a\tb\n1\t2\n"), Separator::Tab);
        assert_eq!(detect(b"a|b\n1|2\n"), Separator::Pipe);
        assert_eq!(detect(b"a,b\n1,2\n"), Separator::Comma);
    }

    #[test]
    fn a_single_column_file_falls_back_to_the_comma() {
        let (columns, rows, separator) =
            read_all(b"name\nAda\n", None, &ImportOptions::default()).unwrap();

        assert_eq!(separator, Separator::Comma);
        assert_eq!(columns, vec!["name"]);
        assert_eq!(rows, vec![vec![text("Ada")]]);
    }

    #[test]
    fn a_given_separator_is_used_as_is() {
        let (columns, _, separator) = read_all(
            b"a;b\n1;2\n",
            Some(Separator::Comma),
            &ImportOptions::default(),
        )
        .unwrap();

        assert_eq!(separator, Separator::Comma);
        assert_eq!(columns, vec!["a;b"]);
    }

    #[test]
    fn a_row_with_another_value_count_reports_its_number() {
        let result = read_all(b"a,b\n1,2\n3\n", None, &ImportOptions::default());

        assert_eq!(
            result.unwrap_err(),
            ImportError::WrongValueCount {
                row: 2,
                expected: 2,
                found: 1
            }
        );
    }

    #[test]
    fn text_that_is_not_utf8_reports_its_row() {
        let options = ImportOptions {
            encoding: Some(TextEncoding::Utf8),
            ..ImportOptions::default()
        };
        let result = read_all(b"name\nAda\nJos\xE9\n", None, &options);

        assert_eq!(result.unwrap_err(), ImportError::NotUtf8 { row: 2 });
    }

    #[test]
    fn a_windows_1252_file_is_detected_and_decoded() {
        let opened = opened(
            b"name;city\nJos\xE9;Pe\xF1alol\xE9n\n",
            &ImportOptions::default(),
        );

        assert_eq!(opened.encoding, TextEncoding::Windows1252);
        assert_eq!(opened.separator, Separator::Semicolon);
        assert_eq!(opened.reader.columns(), ["name", "city"]);
        assert_eq!(
            read_rows(opened.reader),
            vec![vec![text("José"), text("Peñalolén")]]
        );
    }

    #[test]
    fn a_utf16_file_is_detected_by_its_byte_order_mark() {
        let utf16: Vec<u8> = "\u{FEFF}id\tname\r\n1\tJosé\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();

        let opened = opened(&utf16, &ImportOptions::default());

        assert_eq!(opened.encoding, TextEncoding::Utf16);
        assert_eq!(opened.separator, Separator::Tab);
        assert_eq!(opened.reader.columns(), ["id", "name"]);
        assert_eq!(
            read_rows(opened.reader),
            vec![vec![text("1"), text("José")]]
        );
    }

    #[test]
    fn utf8_text_with_accents_stays_utf8() {
        let opened = opened("name\nJosé\n".as_bytes(), &ImportOptions::default());

        assert_eq!(opened.encoding, TextEncoding::Utf8);
        assert_eq!(read_rows(opened.reader), vec![vec![text("José")]]);
    }

    #[test]
    fn a_chosen_encoding_is_used_as_is() {
        let options = ImportOptions {
            encoding: Some(TextEncoding::Windows1252),
            ..ImportOptions::default()
        };

        let opened = opened("name\nJosé\n".as_bytes(), &options);

        assert_eq!(opened.encoding, TextEncoding::Windows1252);
        assert_eq!(read_rows(opened.reader), vec![vec![text("JosÃ©")]]);
    }

    #[test]
    fn a_character_cut_at_the_end_of_the_sample_is_still_utf8() {
        let mut sample = "é".repeat(10).into_bytes();
        sample.pop();

        assert_eq!(detect_encoding(&sample), TextEncoding::Utf8);
    }

    #[test]
    fn an_empty_file_has_no_columns() {
        let result = read_all(b"", None, &ImportOptions::default());

        assert_eq!(result.unwrap_err(), ImportError::NoFileColumns);
    }
}
