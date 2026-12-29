use super::StatementSpan;
use super::dialect::{Dialect, Skipped, is_ident_byte};

/// What one pass over a script found.
pub(super) struct Scan {
    /// The statements that end in a terminator.
    pub(super) spans: Vec<StatementSpan>,
    /// The offset just past the last terminator or `DELIMITER` line: what follows is not a whole statement
    /// unless the script ends there.
    pub(super) rest: usize,
    /// Whether the text from `rest` on has code in it, not only whitespace and comments.
    pub(super) rest_has_code: bool,
}

/// Scans `script` once and returns its statements. All engine differences are delegated to `dialect`.
pub(super) fn split<D: Dialect>(dialect: &D, script: &str) -> Vec<StatementSpan> {
    let mut scan = scan(dialect, script, &mut vec![b';']);
    // A script may leave its last statement without a terminator.
    push_span(
        script,
        scan.rest,
        script.len(),
        scan.rest_has_code,
        &mut scan.spans,
    );
    scan.spans
}

/// One pass over `script`. `delimiter` is the terminator in force at the start and is left as the script's
/// last `DELIMITER` command set it, so a script can be scanned piece by piece.
pub(super) fn scan<D: Dialect>(dialect: &D, script: &str, delimiter: &mut Vec<u8>) -> Scan {
    let bytes = script.as_bytes();
    let mut spans = Vec::new();
    let mut statement = D::Statement::default();
    let mut start = 0;
    let mut has_content = false;
    let mut i = 0;

    // A terminator ends the statement unless the statement is inside a body that owns its `;`. A custom
    // delimiter (MySQL's `DELIMITER`) always ends it: the script already says where the statement ends.
    let terminates = |statement: &D::Statement, delimiter: &[u8], at: usize| {
        (delimiter != b";" || !dialect.inside_body(statement)) && bytes[at..].starts_with(delimiter)
    };

    while i < bytes.len() {
        if !has_content && let Some(command) = dialect.delimiter_command(bytes, i) {
            if let Some(new_delimiter) = command.delimiter {
                *delimiter = new_delimiter;
            }
            i = command.end;
            start = i;
            continue;
        }

        if terminates(&statement, delimiter, i) {
            push_span(script, start, i, has_content, &mut spans);
            i += delimiter.len();
            start = i;
            has_content = false;
            statement = D::Statement::default();
            continue;
        }

        if let Some(skipped) = dialect.skip_opaque(bytes, i) {
            has_content |= matches!(skipped, Skipped::Code(_));
            i = skipped.end();
            continue;
        }

        let byte = bytes[i];
        if is_ident_byte(byte) {
            // A whole word is consumed at once so keywords can be observed and `E'..'`/`$tag$` are only
            // recognised at word starts. A custom delimiter may still cut a word short (`END$$`).
            let word_start = i;
            i += 1;
            while i < bytes.len()
                && is_ident_byte(bytes[i])
                && !terminates(&statement, delimiter, i)
            {
                i += 1;
            }
            has_content = true;
            let word = &bytes[word_start..i];
            if !word[0].is_ascii_digit() {
                dialect.observe_word(&mut statement, word);
            }
            continue;
        }

        if !byte.is_ascii_whitespace() {
            has_content = true;
            dialect.observe_punctuation(&mut statement);
        }
        i += 1;
    }

    Scan {
        spans,
        rest: start,
        rest_has_code: has_content,
    }
}

/// Records `script[start..end]`, trimmed, unless it has no code in it.
fn push_span(
    script: &str,
    start: usize,
    end: usize,
    has_content: bool,
    spans: &mut Vec<StatementSpan>,
) {
    if !has_content {
        return;
    }
    let Some(chunk) = script.get(start..end) else {
        return;
    };
    let trimmed = chunk.trim();
    if trimmed.is_empty() {
        return;
    }
    let start = start + (chunk.len() - chunk.trim_start().len());
    spans.push(StatementSpan {
        start,
        end: start + trimmed.len(),
    });
}
