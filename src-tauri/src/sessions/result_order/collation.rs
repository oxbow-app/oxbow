//! The text order of a sorted result.

use std::cmp::Ordering;

/// Orders text ignoring case first (`apple` < `Banana` < `cherry`), then by code point, so values that differ
/// only in case still have one fixed order (`Apple` < `apple`). The same on every engine and every machine:
/// it does not follow the database's or the system's locale.
pub(super) fn compare_text(a: &str, b: &str) -> Ordering {
    let folded = if a.is_ascii() && b.is_ascii() {
        a.bytes()
            .map(|byte| byte.to_ascii_lowercase())
            .cmp(b.bytes().map(|byte| byte.to_ascii_lowercase()))
    } else {
        a.chars()
            .flat_map(char::to_lowercase)
            .cmp(b.chars().flat_map(char::to_lowercase))
    };
    folded.then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_is_ignored_before_it_breaks_ties() {
        let mut words = vec!["cherry", "apple", "Banana", "Apple"];
        words.sort_by(|a, b| compare_text(a, b));
        assert_eq!(words, ["Apple", "apple", "Banana", "cherry"]);
    }

    #[test]
    fn non_ascii_text_folds_case_too() {
        assert_eq!(compare_text("Ñandú", "ñandú"), Ordering::Less);
        assert_eq!(compare_text("ÉCOLE", "école"), Ordering::Less);
        assert_eq!(compare_text("Ébano", "zorro"), Ordering::Greater);
    }
}
