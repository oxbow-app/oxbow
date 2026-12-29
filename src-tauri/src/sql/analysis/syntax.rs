//! Syntax errors that are certain whatever the engine version and the schema: a string, name or comment that
//! never closes, parentheses that do not pair up, and a statement that starts with no statement keyword.

use super::lexer::{Kind, Lexed};
use super::types::SqlProblem;

/// One error as byte offsets into the script.
pub(super) type Finding = (usize, usize, SqlProblem);

/// Every word that starts a statement in at least one engine Oxbow supports. One list for all of them, so a
/// statement another engine knows is never reported (it fails on the server with the server's own message).
const STATEMENT_WORDS: &[&str] = &[
    "abort",
    "alter",
    "analyse",
    "analyze",
    "attach",
    "backup",
    "begin",
    "binlog",
    "cache",
    "call",
    "case",
    "change",
    "check",
    "checkpoint",
    "checksum",
    "clone",
    "close",
    "cluster",
    "comment",
    "commit",
    "copy",
    "create",
    "deallocate",
    "declare",
    "delete",
    "desc",
    "describe",
    "detach",
    "discard",
    "do",
    "drop",
    "end",
    "execute",
    "explain",
    "fetch",
    "flush",
    "get",
    "grant",
    "handler",
    "help",
    "if",
    "import",
    "insert",
    "install",
    "iterate",
    "kill",
    "leave",
    "listen",
    "load",
    "lock",
    "loop",
    "merge",
    "move",
    "notify",
    "open",
    "optimize",
    "pragma",
    "prepare",
    "purge",
    "reassign",
    "refresh",
    "reindex",
    "release",
    "rename",
    "repair",
    "repeat",
    "replace",
    "reset",
    "resignal",
    "restart",
    "return",
    "revoke",
    "rollback",
    "savepoint",
    "security",
    "select",
    "set",
    "show",
    "shutdown",
    "signal",
    "start",
    "stop",
    "table",
    "truncate",
    "uninstall",
    "unlisten",
    "unlock",
    "update",
    "use",
    "vacuum",
    "values",
    "while",
    "with",
    "xa",
];

/// The certain syntax errors of one lexed statement.
pub(super) fn check(lexed: &Lexed) -> Vec<Finding> {
    if let Some(unterminated) = &lexed.unterminated {
        // Whatever follows was swallowed, so nothing after it can be judged.
        return vec![unterminated.clone()];
    }
    if lexed.has_executable_comment {
        return Vec::new();
    }
    let mut findings = parentheses(lexed);
    if let Some(finding) = unknown_statement(lexed) {
        findings.push(finding);
    }
    findings
}

fn parentheses(lexed: &Lexed) -> Vec<Finding> {
    let mut open = Vec::new();
    let mut findings = Vec::new();
    for token in &lexed.tokens {
        match token.kind {
            Kind::Punct(b'(') => open.push(token),
            Kind::Punct(b')') if open.pop().is_none() => {
                findings.push((token.start, token.end, SqlProblem::UnopenedParenthesis));
            }
            _ => {}
        }
    }
    findings.extend(
        open.into_iter()
            .map(|token| (token.start, token.end, SqlProblem::UnclosedParenthesis)),
    );
    findings
}

/// A statement whose first word starts no statement. A word followed by `:` is a label and is left alone.
fn unknown_statement(lexed: &Lexed) -> Option<Finding> {
    let first = lexed.tokens.first()?;
    if first.kind != Kind::Word {
        return None;
    }
    if lexed.tokens.get(1).is_some_and(|next| next.is_punct(b':')) {
        return None;
    }
    let word = first.value.to_ascii_lowercase();
    if STATEMENT_WORDS.binary_search(&word.as_str()).is_ok() {
        return None;
    }
    Some((
        first.start,
        first.end,
        SqlProblem::UnknownStatement {
            word: first.value.clone(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_statement_words_are_sorted_for_the_binary_search() {
        assert!(STATEMENT_WORDS.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
