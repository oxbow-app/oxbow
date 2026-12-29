//! Checks a fragment of SQL meant to sit inside a statement written by Oxbow, such as the condition of a
//! table tab's filter: `SELECT ... WHERE (\n<condition>\n) ORDER BY ... LIMIT ...`. The fragment is user SQL
//! on purpose, but it must not end the statement, open a string or comment that swallows the rest, or close
//! the parenthesis around it.

use super::dialect::{Dialect, Skipped, is_ident_byte};

/// Why a condition cannot be placed inside a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ConditionIssue {
    #[error("The filter cannot contain `;`: it must be a single condition.")]
    Semicolon,
    #[error("The filter has a string, quoted name or comment that is never closed.")]
    Unterminated,
    #[error("The filter's parentheses are not balanced.")]
    UnbalancedParentheses,
    #[error("The filter cannot contain an executable comment (`/*! ... */`).")]
    ExecutableComment,
    /// Only `check_fragment` (types and defaults) refuses comments; a filter may have them.
    #[error("A type or default cannot contain a comment.")]
    Comment,
}

/// Scans `text` followed by a newline and a sentinel `;`. A string or comment left open swallows the
/// sentinel, so finding it exactly at the end proves every token closed; a `;` found earlier is the user's.
pub(super) fn check<D: Dialect>(dialect: &D, text: &str) -> Result<(), ConditionIssue> {
    let probe = format!("{text}\n;");
    let bytes = probe.as_bytes();
    let sentinel = bytes.len() - 1;
    let mut depth: usize = 0;
    let mut i = 0;
    while i < bytes.len() {
        if let Some(skipped) = dialect.skip_opaque(bytes, i) {
            // Only MySQL's `/*! ... */` is a block comment that counts as code: it runs, so it could hide
            // anything from this check.
            if matches!(skipped, Skipped::Code(_)) && bytes[i..].starts_with(b"/*") {
                return Err(ConditionIssue::ExecutableComment);
            }
            i = skipped.end();
            continue;
        }
        match bytes[i] {
            b';' if i == sentinel => {
                return if depth == 0 {
                    Ok(())
                } else {
                    Err(ConditionIssue::UnbalancedParentheses)
                };
            }
            b';' => return Err(ConditionIssue::Semicolon),
            b'(' => depth += 1,
            b')' => {
                depth = depth
                    .checked_sub(1)
                    .ok_or(ConditionIssue::UnbalancedParentheses)?;
            }
            byte if is_ident_byte(byte) => {
                // Whole words, as in the splitter, so `E'..'` and `$tag$` are only recognised at word starts.
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    Err(ConditionIssue::Unterminated)
}
/// Whether `text` holds a comment outside strings and quoted names (a `/*! */` too).
pub(super) fn has_comment<D: Dialect>(dialect: &D, text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(skipped) = dialect.skip_opaque(bytes, i) {
            if matches!(skipped, Skipped::Comment(_)) || bytes[i..].starts_with(b"/*") {
                return true;
            }
            i = skipped.end();
            continue;
        }
        i += 1;
    }
    false
}
