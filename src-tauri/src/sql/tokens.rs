use super::dialect::{Dialect, Skipped, is_ident_byte};

/// A token of one statement that says something about what the statement does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Token<'a> {
    /// A bare word: a keyword or an unquoted name.
    Word(&'a str),
    /// The text inside a quoted identifier (`"x"`, `` `x` ``). In MySQL a double-quoted string looks the same.
    Quoted(&'a str),
    /// A MySQL executable comment (`/*! ... */`), which the server runs as SQL.
    ExecutableComment,
}

/// The tokens of `statement` outside strings and comments, in order, with the same lexical rules as the splitter.
pub(super) fn tokens<'a, D: Dialect>(dialect: &D, statement: &'a str) -> Vec<Token<'a>> {
    let bytes = statement.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(skipped) = dialect.skip_opaque(bytes, i) {
            let end = skipped.end();
            if matches!(skipped, Skipped::Code(_))
                && let Some(token) = opaque_token(statement, i, end)
            {
                tokens.push(token);
            }
            i = end;
            continue;
        }
        if is_ident_byte(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_ident_byte(bytes[i]) {
                i += 1;
            }
            // Every special byte is ASCII, so `start..i` falls on char boundaries.
            if !bytes[start].is_ascii_digit()
                && let Some(word) = statement.get(start..i)
            {
                tokens.push(Token::Word(word));
            }
            continue;
        }
        i += 1;
    }
    tokens
}

/// The token for the opaque code at `start..end`: a quoted identifier or an executable comment. Strings in
/// single quotes and dollar-quoted bodies are data and give none.
fn opaque_token(statement: &str, start: usize, end: usize) -> Option<Token<'_>> {
    let text = statement.get(start..end)?;
    if text.starts_with("/*!") {
        return Some(Token::ExecutableComment);
    }
    let quote = text.chars().next()?;
    if quote != '"' && quote != '`' {
        return None;
    }
    let inner = text.strip_prefix(quote)?;
    Some(Token::Quoted(inner.strip_suffix(quote).unwrap_or(inner)))
}
