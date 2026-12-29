/// A lexical token the splitter must not look inside.
pub(super) enum Skipped {
    /// A comment: it does not make a statement worth running.
    Comment(usize),
    /// A string, quoted identifier or executable comment: real SQL.
    Code(usize),
}

impl Skipped {
    /// The index just past the token.
    pub(super) fn end(&self) -> usize {
        match self {
            Skipped::Comment(end) | Skipped::Code(end) => *end,
        }
    }
}

/// A client-side command line that changes the terminator (MySQL's `DELIMITER`).
pub(super) struct DelimiterCommand {
    /// The index just past the command line, including its newline.
    pub(super) end: usize,
    /// The new terminator; `None` when the command carried no usable argument.
    pub(super) delimiter: Option<Vec<u8>>,
}

/// The lexical rules the splitter depends on.
/// Supporting a new engine means a new implementation and one arm in `split_statements`.
pub(super) trait Dialect {
    /// Per-statement state, reset at every statement boundary.
    type Statement: Default;

    /// The token starting at `i` that cannot contain a terminator, if any.
    /// The returned end is always greater than `i`; unterminated tokens end at `bytes.len()`.
    fn skip_opaque(&self, bytes: &[u8], i: usize) -> Option<Skipped>;

    /// Called for every bare word (not inside a string or comment) of the current statement.
    fn observe_word(&self, _statement: &mut Self::Statement, _word: &[u8]) {}

    /// Called for every punctuation byte (not whitespace, not part of a word, string or comment) of the
    /// current statement that does not end it, such as a `;` inside a body or a `,`.
    fn observe_punctuation(&self, _statement: &mut Self::Statement) {}

    /// Whether the current statement is inside a body whose `;` do not end it.
    fn inside_body(&self, _statement: &Self::Statement) -> bool {
        false
    }

    /// A terminator-changing command starting at `i`, if the dialect has one.
    fn delimiter_command(&self, _bytes: &[u8], _i: usize) -> Option<DelimiterCommand> {
        None
    }

    /// Whether a bare `?` is a query parameter, as the engine's own placeholder. Off where `?` is an
    /// operator (PostgreSQL's JSON key tests).
    fn question_mark_parameters(&self) -> bool {
        false
    }
}

pub(super) fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

/// The end of the quoted token opening at `open`. A doubled quote always escapes; a backslash escapes the next
/// byte only when `backslash` is set.
fn skip_quoted(bytes: &[u8], open: usize, backslash: bool) -> usize {
    let quote = bytes[open];
    let mut i = open + 1;
    while i < bytes.len() {
        let byte = bytes[i];
        if backslash && byte == b'\\' {
            i += 2;
        } else if byte == quote {
            if bytes.get(i + 1) == Some(&quote) {
                i += 2;
            } else {
                return i + 1;
            }
        } else {
            i += 1;
        }
    }
    bytes.len()
}

/// The end of the line comment at `start`: the newline is not part of it.
fn skip_line(bytes: &[u8], start: usize) -> usize {
    bytes[start..]
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(bytes.len(), |offset| start + offset)
}

/// The end of the block comment opening at `open`; `nested` makes `/* /* */ */` a single comment.
fn skip_block(bytes: &[u8], open: usize, nested: bool) -> usize {
    let mut depth = 1;
    let mut i = open + 2;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"*/") {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return i;
            }
        } else if nested && bytes[i..].starts_with(b"/*") {
            depth += 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    bytes.len()
}

fn find(haystack: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    haystack
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| from + offset)
}

// ---------------------------------------------------------------------------------------------------------------
// PostgreSQL

pub(super) struct Postgres;

/// Where a statement is in the `CREATE [OR REPLACE] FUNCTION|PROCEDURE ... BEGIN ATOMIC ... END` pattern.
///
/// SQL-standard function bodies (PostgreSQL 14+) hold bare `;`, so the statement only ends at the `END` that closes
/// the `BEGIN ATOMIC`. Heuristic: the statement must start with that exact `CREATE` head, then the word `ATOMIC`
/// must directly follow the word `BEGIN`. Inside the body every `CASE` opens a level and every `END` closes one;
/// the body ends when the levels reach zero. Words in strings and comments are never seen.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum PostgresStatement {
    #[default]
    Start,
    AfterCreate,
    AfterOr,
    AfterReplace,
    /// Past `FUNCTION|PROCEDURE`, looking for `BEGIN ATOMIC`.
    Routine {
        after_begin: bool,
    },
    Body {
        depth: usize,
    },
    /// Not a pattern we track, or its body already ended.
    Plain,
}

impl Dialect for Postgres {
    type Statement = PostgresStatement;

    fn skip_opaque(&self, bytes: &[u8], i: usize) -> Option<Skipped> {
        match bytes[i] {
            b'\'' | b'"' => Some(Skipped::Code(skip_quoted(bytes, i, false))),
            // Words are consumed whole by the splitter, so this `E` is always the start of a word:
            // `NE'x'` never gets here.
            b'e' | b'E' if bytes.get(i + 1) == Some(&b'\'') => {
                Some(Skipped::Code(skip_quoted(bytes, i + 1, true)))
            }
            b'-' if bytes.get(i + 1) == Some(&b'-') => Some(Skipped::Comment(skip_line(bytes, i))),
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                Some(Skipped::Comment(skip_block(bytes, i, true)))
            }
            b'$' => skip_dollar_quoted(bytes, i).map(Skipped::Code),
            _ => None,
        }
    }

    fn observe_word(&self, statement: &mut PostgresStatement, word: &[u8]) {
        use PostgresStatement::*;
        let is = |keyword: &str| word.eq_ignore_ascii_case(keyword.as_bytes());
        *statement = match *statement {
            Start if is("create") => AfterCreate,
            AfterCreate if is("or") => AfterOr,
            AfterCreate | AfterReplace if is("function") || is("procedure") => {
                Routine { after_begin: false }
            }
            AfterOr if is("replace") => AfterReplace,
            Routine { after_begin: true } if is("atomic") => Body { depth: 1 },
            Routine { .. } => Routine {
                after_begin: is("begin"),
            },
            Body { depth } if is("case") => Body { depth: depth + 1 },
            Body { depth: 1 } if is("end") => Plain,
            Body { depth } if is("end") => Body { depth: depth - 1 },
            Body { depth } => Body { depth },
            _ => Plain,
        };
    }

    fn inside_body(&self, statement: &PostgresStatement) -> bool {
        matches!(statement, PostgresStatement::Body { .. })
    }
}

/// `$$...$$` or `$tag$...$tag$` starting at `open`. `$1` is a parameter, not a quote.
fn skip_dollar_quoted(bytes: &[u8], open: usize) -> Option<usize> {
    let mut tag_end = open + 1;
    let first = *bytes.get(tag_end)?;
    if first != b'$' {
        if !(first.is_ascii_alphabetic() || first == b'_' || first >= 0x80) {
            return None;
        }
        while bytes
            .get(tag_end)
            .is_some_and(|&byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80)
        {
            tag_end += 1;
        }
        if bytes.get(tag_end) != Some(&b'$') {
            return None;
        }
    }
    let delimiter = &bytes[open..=tag_end];
    Some(find(bytes, tag_end + 1, delimiter).map_or(bytes.len(), |at| at + delimiter.len()))
}

// ---------------------------------------------------------------------------------------------------------------
// MySQL

pub(super) struct MySql;

/// Where a statement is in the `CREATE [DEFINER = ...] PROCEDURE|FUNCTION|TRIGGER|EVENT ... BEGIN ... END`
/// pattern, so a compound body written without `DELIMITER` stays one statement, as in other GUI clients.
///
/// Heuristic: after `CREATE`, the words up to the object kind (`DEFINER`, the definer's name...) are skipped;
/// a kind other than a routine, trigger or event ends the tracking. In the routine the first `BEGIN` opens the
/// body. Inside it `BEGIN` and `CASE` open a level and `END` closes one, except `END IF`, `END LOOP`,
/// `END WHILE` and `END REPEAT`, which close blocks whose opening word is not counted (`IF` and `REPEAT` are
/// also functions). The splitter only honors the body with the default `;` terminator: after `DELIMITER` the
/// script already says where the statement ends.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum MySqlStatement {
    #[default]
    Start,
    /// Past `CREATE`, before the object kind.
    AfterCreate,
    /// Past `PROCEDURE|FUNCTION|TRIGGER|EVENT`, looking for `BEGIN`.
    Routine,
    /// `ending` is set right after an `END`, until the next word says what it closes.
    Body { depth: usize, ending: bool },
    /// Not a pattern we track, or its body already ended.
    Plain,
}

/// Object kinds after `CREATE` that never have a compound body.
const PLAIN_CREATE_KINDS: [&str; 13] = [
    "table",
    "view",
    "index",
    "database",
    "schema",
    "user",
    "role",
    "tablespace",
    "server",
    "logfile",
    "spatial",
    "resource",
    "undo",
];

/// The state after a word inside a body at `depth`, with no `END` pending.
fn body_word(depth: usize, word: &[u8]) -> MySqlStatement {
    let is = |keyword: &str| word.eq_ignore_ascii_case(keyword.as_bytes());
    let (depth, ending) = if is("begin") || is("case") {
        (depth + 1, false)
    } else {
        (depth, is("end"))
    };
    MySqlStatement::Body { depth, ending }
}

/// The state after an `END` closed one level at `depth`.
fn close(depth: usize) -> MySqlStatement {
    if depth <= 1 {
        MySqlStatement::Plain
    } else {
        MySqlStatement::Body {
            depth: depth - 1,
            ending: false,
        }
    }
}

impl Dialect for MySql {
    type Statement = MySqlStatement;

    fn observe_word(&self, statement: &mut MySqlStatement, word: &[u8]) {
        use MySqlStatement::*;
        let is = |keyword: &str| word.eq_ignore_ascii_case(keyword.as_bytes());
        *statement = match *statement {
            Start if is("create") => AfterCreate,
            AfterCreate if is("procedure") || is("function") || is("trigger") || is("event") => {
                Routine
            }
            AfterCreate if PLAIN_CREATE_KINDS.iter().any(|kind| is(kind)) => Plain,
            AfterCreate => AfterCreate,
            Routine if is("begin") => Body {
                depth: 1,
                ending: false,
            },
            Routine => Routine,
            // `END IF|LOOP|WHILE|REPEAT` closes a block that was never counted.
            Body {
                depth,
                ending: true,
            } if is("if") || is("loop") || is("while") || is("repeat") => Body {
                depth,
                ending: false,
            },
            // `END CASE` closes the `CASE`.
            Body {
                depth,
                ending: true,
            } if is("case") => close(depth),
            // `END label`, or `END` followed by the next statement of the body: the `END` closed a level.
            Body {
                depth,
                ending: true,
            } => match close(depth) {
                Body { depth, .. } => body_word(depth, word),
                other => other,
            },
            Body { depth, .. } => body_word(depth, word),
            _ => Plain,
        };
    }

    /// Punctuation right after an `END` (`END;`, `END,`) means that `END` closed a level: a following `IF`,
    /// `CASE`, `WHILE` or `REPEAT` starts something new instead of naming the block the `END` closes.
    fn observe_punctuation(&self, statement: &mut MySqlStatement) {
        if let MySqlStatement::Body {
            depth,
            ending: true,
        } = *statement
        {
            *statement = close(depth);
        }
    }

    /// A pending `END` at the outermost level already closed the body, so the next `;` ends the statement.
    fn question_mark_parameters(&self) -> bool {
        true
    }

    fn inside_body(&self, statement: &MySqlStatement) -> bool {
        match *statement {
            MySqlStatement::Body { depth, ending } => depth > usize::from(ending),
            _ => false,
        }
    }

    fn skip_opaque(&self, bytes: &[u8], i: usize) -> Option<Skipped> {
        match bytes[i] {
            b'\'' | b'"' => Some(Skipped::Code(skip_quoted(bytes, i, true))),
            b'`' => Some(Skipped::Code(skip_quoted(bytes, i, false))),
            b'#' => Some(Skipped::Comment(skip_line(bytes, i))),
            // `--` starts a comment only before whitespace or the end of input: `a--1` is arithmetic.
            b'-' if bytes.get(i + 1) == Some(&b'-')
                && bytes
                    .get(i + 2)
                    .is_none_or(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control()) =>
            {
                Some(Skipped::Comment(skip_line(bytes, i)))
            }
            // `/*! ... */` runs on the server, so a chunk made only of one is still a statement.
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                let end = skip_block(bytes, i, false);
                Some(if bytes.get(i + 2) == Some(&b'!') {
                    Skipped::Code(end)
                } else {
                    Skipped::Comment(end)
                })
            }
            _ => None,
        }
    }

    /// `DELIMITER xx` on its own line (the `mysql` client's rules, simplified): it must be the first thing on the
    /// line, and only the first whitespace-separated word after it is the new delimiter. A backslash is not
    /// allowed in a delimiter, so such a command changes nothing.
    fn delimiter_command(&self, bytes: &[u8], i: usize) -> Option<DelimiterCommand> {
        const KEYWORD: &[u8] = b"delimiter";
        if !matches!(bytes[i], b'd' | b'D') {
            return None;
        }
        let keyword_end = i + KEYWORD.len();
        if !bytes.get(i..keyword_end)?.eq_ignore_ascii_case(KEYWORD) {
            return None;
        }
        if bytes
            .get(keyword_end)
            .is_some_and(|byte| !byte.is_ascii_whitespace())
        {
            return None;
        }
        let line_start = bytes[..i]
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(0, |at| at + 1);
        if !bytes[line_start..i]
            .iter()
            .all(|&byte| byte == b' ' || byte == b'\t')
        {
            return None;
        }
        let line_end = skip_line(bytes, i);
        let argument = bytes[keyword_end..line_end]
            .split(|byte| byte.is_ascii_whitespace())
            .find(|word| !word.is_empty())
            .filter(|word| !word.contains(&b'\\'));
        Some(DelimiterCommand {
            end: (line_end + 1).min(bytes.len()),
            delimiter: argument.map(<[u8]>::to_vec),
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// SQLite

pub(super) struct Sqlite;

/// Where a statement is in the `CREATE [TEMP] TRIGGER ... BEGIN ... END` pattern, the only SQLite statement
/// with `;` inside. In the body `CASE` opens a level and `END` closes one.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum SqliteStatement {
    #[default]
    Start,
    AfterCreate,
    Trigger,
    Body {
        depth: usize,
    },
    /// Not a trigger, or its body already ended.
    Plain,
}

impl Dialect for Sqlite {
    type Statement = SqliteStatement;

    fn skip_opaque(&self, bytes: &[u8], i: usize) -> Option<Skipped> {
        match bytes[i] {
            b'\'' | b'"' | b'`' => Some(Skipped::Code(skip_quoted(bytes, i, false))),
            b'[' => Some(Skipped::Code(
                find(bytes, i + 1, b"]").map_or(bytes.len(), |close| close + 1),
            )),
            b'-' if bytes.get(i + 1) == Some(&b'-') => Some(Skipped::Comment(skip_line(bytes, i))),
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                Some(Skipped::Comment(skip_block(bytes, i, false)))
            }
            _ => None,
        }
    }

    fn observe_word(&self, statement: &mut SqliteStatement, word: &[u8]) {
        use SqliteStatement::*;
        let is = |keyword: &str| word.eq_ignore_ascii_case(keyword.as_bytes());
        *statement = match *statement {
            Start if is("create") => AfterCreate,
            AfterCreate if is("temp") || is("temporary") => AfterCreate,
            AfterCreate if is("trigger") => Trigger,
            Trigger if is("begin") => Body { depth: 1 },
            Trigger => Trigger,
            Body { depth } if is("case") => Body { depth: depth + 1 },
            Body { depth: 1 } if is("end") => Plain,
            Body { depth } if is("end") => Body { depth: depth - 1 },
            Body { depth } => Body { depth },
            _ => Plain,
        };
    }

    fn question_mark_parameters(&self) -> bool {
        true
    }

    fn inside_body(&self, statement: &SqliteStatement) -> bool {
        matches!(statement, SqliteStatement::Body { .. })
    }
}
