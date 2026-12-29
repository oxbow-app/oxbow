//! Tokens of one statement for the analysis, cut with the splitter's lexical rules so the two never disagree
//! on what is a string, a comment or a name.

use crate::sql::dialect::{Skipped, is_ident_byte};

use super::rules::Rules;
use super::types::SqlProblem;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A bare word: a keyword or an unquoted name.
    Word,
    /// A quoted name; `quote` is its opening character.
    Name { quote: u8 },
    /// A string or any other literal that names nothing (a dollar-quoted body, a MySQL double-quoted string).
    Text,
    /// A number, or a word that starts with `$` (a `$1` parameter).
    Number,
    /// One byte of punctuation.
    Punct(u8),
}

/// One token; `start..end` are byte offsets into the script, and `value` is the unquoted name of a word or
/// a quoted name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    pub(super) kind: Kind,
    pub(super) value: String,
    pub(super) start: usize,
    pub(super) end: usize,
}

impl Token {
    pub(super) fn is_word(&self, keyword: &str) -> bool {
        self.kind == Kind::Word && self.value.eq_ignore_ascii_case(keyword)
    }

    pub(super) fn is_punct(&self, byte: u8) -> bool {
        self.kind == Kind::Punct(byte)
    }

    /// A word or a quoted name: something that can name a table, a column or an alias.
    pub(super) fn is_name(&self) -> bool {
        matches!(self.kind, Kind::Word | Kind::Name { .. })
    }
}

/// What lexing one statement found.
pub(super) struct Lexed {
    pub(super) tokens: Vec<Token>,
    /// A string, quoted name or comment that never closes: it runs to the end of the script.
    pub(super) unterminated: Option<(usize, usize, SqlProblem)>,
    /// A MySQL executable comment (`/*! ... */`): SQL the analysis cannot see, so it checks nothing else.
    pub(super) has_executable_comment: bool,
}

/// The tokens of `script[from..to]`, with offsets into `script`. Comments are dropped.
pub(super) fn lex<R: Rules>(rules: &R, script: &str, from: usize, to: usize) -> Lexed {
    let text = script.get(from..to).unwrap_or_default();
    let bytes = text.as_bytes();
    let mut lexed = Lexed {
        tokens: Vec::new(),
        unterminated: None,
        has_executable_comment: false,
    };
    let mut i = 0;
    while i < bytes.len() {
        if let Some(skipped) = rules.skip_opaque(bytes, i) {
            let end = skipped.end();
            if end == bytes.len() && lexed.unterminated.is_none() {
                lexed.unterminated =
                    unterminated(rules, text, i).map(|problem| (from + i, from + end, problem));
            }
            if let Skipped::Code(_) = skipped {
                push_opaque(rules, text, from, i, end, &mut lexed);
            }
            i = end;
            continue;
        }
        let byte = bytes[i];
        if is_ident_byte(byte) {
            let start = i;
            while i < bytes.len() && is_ident_byte(bytes[i]) {
                i += 1;
            }
            // Every special byte is ASCII, so `start..i` falls on char boundaries.
            let word = text.get(start..i).unwrap_or_default();
            let kind = if byte.is_ascii_digit() || byte == b'$' {
                Kind::Number
            } else {
                Kind::Word
            };
            lexed.tokens.push(Token {
                kind,
                value: word.to_owned(),
                start: from + start,
                end: from + i,
            });
            continue;
        }
        if !byte.is_ascii_whitespace() {
            lexed.tokens.push(Token {
                kind: Kind::Punct(byte),
                value: String::new(),
                start: from + i,
                end: from + i + 1,
            });
        }
        i += 1;
    }
    lexed
}

/// Records the string, quoted name or executable comment at `start..end` of `text`.
fn push_opaque<R: Rules>(
    rules: &R,
    text: &str,
    from: usize,
    start: usize,
    end: usize,
    lexed: &mut Lexed,
) {
    let raw = text.get(start..end).unwrap_or_default();
    if raw.starts_with("/*") {
        lexed.has_executable_comment = true;
        return;
    }
    let quote = raw.as_bytes().first().copied().unwrap_or_default();
    let kind = if rules.is_name_quote(quote) {
        Kind::Name { quote }
    } else {
        Kind::Text
    };
    let value = match kind {
        Kind::Name { quote } => unquote(raw, quote),
        _ => String::new(),
    };
    lexed.tokens.push(Token {
        kind,
        value,
        start: from + start,
        end: from + end,
    });
}

/// The text of a quoted name without its quotes, with doubled quotes undone.
fn unquote(raw: &str, quote: u8) -> String {
    let close = if quote == b'[' {
        ']'
    } else {
        char::from(quote)
    };
    let inner = raw.get(1..).unwrap_or_default();
    let inner = inner.strip_suffix(close).unwrap_or(inner);
    if quote == b'[' {
        return inner.to_owned();
    }
    let doubled = format!("{close}{close}");
    inner.replace(&doubled, &close.to_string())
}

/// What is unterminated about the token at `start` of `text`, which runs to the end of `text`; `None` when it
/// is closed after all (it just ends the text) or is a line comment.
fn unterminated<R: Rules>(rules: &R, text: &str, start: usize) -> Option<SqlProblem> {
    let rest = text.get(start..).unwrap_or_default();
    if rest.starts_with("--") || rest.starts_with('#') {
        return None;
    }
    // A closed token keeps its end when more text follows; an unclosed one swallows that text too.
    let probe = format!("{rest} ");
    let end = rules.skip_opaque(probe.as_bytes(), 0)?.end();
    if end < probe.len() {
        return None;
    }
    let first = rest.as_bytes().first().copied().unwrap_or_default();
    Some(if rest.starts_with("/*") {
        SqlProblem::UnterminatedComment
    } else if rules.is_name_quote(first) {
        SqlProblem::UnterminatedQuotedName
    } else {
        SqlProblem::UnterminatedString
    })
}
