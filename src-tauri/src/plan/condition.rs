//! Which columns of a table a plan's condition compares, for index suggestions. It reads the plain cases
//! only (`a = 1 AND b > 2`, `o.customer_id = c.id`) and gives up on the rest: a suggestion built on a
//! condition it half understood would be worse than none.

/// A column of the scanned table that a condition compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparedColumn {
    pub name: String,
    /// `=` rather than a range (`<`, `>=`).
    pub equality: bool,
    /// The other side is a column of another table, not a value.
    pub join: bool,
}

/// The table a condition is read for.
#[derive(Debug, Clone, Copy)]
pub struct Target<'a> {
    /// What the statement may call the table: its name and its alias.
    pub names: &'a [&'a str],
    pub columns: &'a [String],
    /// Only count a column written with the table's name before it (`o.status`). For a condition of
    /// another step, where a bare `status` could belong to any table.
    pub qualified_only: bool,
}

const COMPARISONS: [(&str, bool); 5] = [
    ("<=", false),
    (">=", false),
    ("=", true),
    ("<", false),
    (">", false),
];

/// The columns of `target` that `condition` compares, in the order written. Empty when the condition has
/// an `OR` or a `NOT` (an index on one side would not serve it) or nothing in it is a plain comparison of
/// a column.
pub fn compared_columns(condition: &str, target: Target<'_>) -> Vec<ComparedColumn> {
    let padded = format!(" {} ", condition.to_ascii_lowercase());
    if [" or ", " not ", "(not "]
        .iter()
        .any(|word| padded.contains(word))
    {
        return Vec::new();
    }
    let mut found: Vec<ComparedColumn> = Vec::new();
    for part in split_and(condition) {
        let Some(column) = comparison(part, target) else {
            continue;
        };
        if !found.iter().any(|other| other.name == column.name) {
            found.push(column);
        }
    }
    found
}

/// The condition's parts between its `AND`s.
fn split_and(condition: &str) -> Vec<&str> {
    let lower = condition.to_ascii_lowercase();
    let mut parts = Vec::new();
    let mut start = 0;
    for (at, _) in lower.match_indices(" and ") {
        parts.push(&condition[start..at]);
        start = at + " and ".len();
    }
    parts.push(&condition[start..]);
    parts
}

fn comparison(part: &str, target: Target<'_>) -> Option<ComparedColumn> {
    let (left, right, equality) = split_comparison(part)?;
    let left_column = column_of(left, target);
    let right_column = column_of(right, target).filter(|_| equality);
    let (name, other) = match (left_column, right_column) {
        (Some(name), _) => (name, right),
        (None, Some(name)) => (name, left),
        (None, None) => return None,
    };
    Some(ComparedColumn {
        name,
        equality,
        join: is_other_column(other, target),
    })
}

/// The two sides of the first comparison in `part`, and whether it is an equality. `None` without one, or
/// with `<>` and `!=`, which no index serves.
fn split_comparison(part: &str) -> Option<(&str, &str, bool)> {
    let mut quote: Option<char> = None;
    for (at, character) in part.char_indices() {
        if let Some(open) = quote {
            if character == open {
                quote = None;
            }
            continue;
        }
        if character == '\'' {
            quote = Some(character);
            continue;
        }
        let rest = &part[at..];
        if rest.starts_with("<>") || rest.starts_with("!=") {
            return None;
        }
        let matched = COMPARISONS
            .iter()
            .find(|(operator, _)| rest.starts_with(operator));
        if let Some((operator, equality)) = matched {
            return Some((&part[..at], &rest[operator.len()..], *equality));
        }
    }
    None
}

/// The column of the target that `side` is, when it is nothing but that column: `status`, `o.status`,
/// `` `oxbow`.`o`.`status` ``, `(status)::text`. A column inside a function call or an expression is not
/// one an index on the column serves.
fn column_of(side: &str, target: Target<'_>) -> Option<String> {
    let parts = reference_parts(side)?;
    let (column, qualifiers) = parts.split_last()?;
    let known = target
        .columns
        .iter()
        .find(|name| name.eq_ignore_ascii_case(column))?;
    let Some(qualifier) = qualifiers.last() else {
        return (!target.qualified_only).then(|| known.clone());
    };
    target
        .names
        .iter()
        .any(|name| name.eq_ignore_ascii_case(qualifier))
        .then(|| known.clone())
}

/// Whether `side` is a column of some other table (`c.id`), which makes the comparison a join.
fn is_other_column(side: &str, target: Target<'_>) -> bool {
    let Some(parts) = reference_parts(side) else {
        return false;
    };
    let [.., qualifier, _] = parts.as_slice() else {
        return false;
    };
    !target
        .names
        .iter()
        .any(|name| name.eq_ignore_ascii_case(qualifier))
}

/// The names of a dotted reference without their quotes, or `None` when `side` is anything else (a value,
/// a function call, arithmetic).
fn reference_parts(side: &str) -> Option<Vec<String>> {
    let side = strip_parentheses(side);
    // PostgreSQL prints the type it compares as: `(status)::text`.
    let side = match side.split_once("::") {
        Some((value, cast)) if is_type_name(cast) => strip_parentheses(value),
        _ => side,
    };
    if side.is_empty() {
        return None;
    }
    let parts: Vec<String> = side.split('.').map(unquoted).collect::<Option<_>>()?;
    let is_number = parts
        .first()
        .is_some_and(|part| part.starts_with(|first: char| first.is_ascii_digit()));
    (!is_number).then_some(parts)
}

fn is_type_name(cast: &str) -> bool {
    !cast.is_empty()
        && cast
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || " _[]\"".contains(character))
}

/// `side` without the parentheses around the whole of it.
fn strip_parentheses(side: &str) -> &str {
    let mut side = side.trim();
    while let Some(inner) = side
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        side = inner.trim();
    }
    // A condition's own parentheses are split apart with it: `(a = 1` and `b = 2)`.
    side.trim_start_matches('(').trim_end_matches(')').trim()
}

/// One name of a reference without its quotes; `None` when it is not a single name.
fn unquoted(part: &str) -> Option<String> {
    let part = part.trim();
    for quote in ['"', '`'] {
        if let Some(inner) = part
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return (!inner.is_empty() && !inner.contains(quote)).then(|| inner.to_owned());
        }
    }
    let plain = !part.is_empty()
        && part
            .chars()
            .all(|character| character.is_alphanumeric() || character == '_' || character == '$');
    plain.then(|| part.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns() -> Vec<String> {
        ["id", "customer_id", "status", "total"]
            .map(String::from)
            .to_vec()
    }

    fn own(condition: &str) -> Vec<(String, bool, bool)> {
        let columns = columns();
        let target = Target {
            names: &["plan_orders", "o"],
            columns: &columns,
            qualified_only: false,
        };
        summary(compared_columns(condition, target))
    }

    fn elsewhere(condition: &str) -> Vec<(String, bool, bool)> {
        let columns = columns();
        let target = Target {
            names: &["plan_orders", "o"],
            columns: &columns,
            qualified_only: true,
        };
        summary(compared_columns(condition, target))
    }

    fn summary(found: Vec<ComparedColumn>) -> Vec<(String, bool, bool)> {
        found
            .into_iter()
            .map(|column| (column.name, column.equality, column.join))
            .collect()
    }

    fn filter(name: &str, equality: bool) -> (String, bool, bool) {
        (name.to_owned(), equality, false)
    }

    #[test]
    fn each_engines_spelling_of_a_filter_names_its_column() {
        // PostgreSQL, MySQL's JSON, MariaDB's JSON and MySQL's tree.
        for condition in [
            "(status = 'refunded'::text)",
            "((status)::text = 'refunded'::text)",
            "(`oxbow`.`o`.`status` = 'refunded')",
            "o.`status` = 'refunded'",
            "(o.`status` = 'refunded')",
        ] {
            assert_eq!(own(condition), [filter("status", true)], "{condition}");
        }
    }

    #[test]
    fn equalities_and_ranges_are_told_apart_in_the_order_written() {
        assert_eq!(
            own("((total > '5'::numeric) AND (status = 'paid'::text) AND (customer_id <= 9))"),
            [
                filter("total", false),
                filter("status", true),
                filter("customer_id", false)
            ]
        );
    }

    #[test]
    fn a_join_names_the_column_on_the_tables_own_side() {
        let join = [("customer_id".to_owned(), true, true)];
        assert_eq!(elsewhere("(o.customer_id = c.id)"), join);
        assert_eq!(elsewhere("(c.id = o.customer_id)"), join);
        assert_eq!(own("(`oxbow`.`c`.`id` = `oxbow`.`o`.`customer_id`)"), join);
    }

    #[test]
    fn another_steps_condition_only_counts_columns_written_with_the_table() {
        assert!(elsewhere("(status = 'refunded'::text)").is_empty());
        assert!(elsewhere("(c.status = 'x')").is_empty());
    }

    #[test]
    fn conditions_no_single_index_serves_give_nothing() {
        for condition in [
            "((status = 'paid'::text) OR (total > '5'::numeric))",
            "(NOT (status = 'paid'::text))",
            "(status <> 'paid'::text)",
            "(status != 'paid')",
            "(lower(status) = 'paid'::text)",
            "((total + '1'::numeric) > '5'::numeric)",
            "(status ~~ 'pa%'::text)",
            "(5 = 5)",
            "(unknown_column = 1)",
        ] {
            assert!(own(condition).is_empty(), "{condition}");
        }
    }

    #[test]
    fn an_operator_inside_a_string_is_not_the_comparison() {
        assert_eq!(own("(status = 'a<b')"), [filter("status", true)]);
        assert!(own("('a=b' ~~ status)").is_empty());
    }

    #[test]
    fn a_column_is_named_once() {
        assert_eq!(
            own("((total >= '5'::numeric) AND (total <= '9'::numeric))"),
            [filter("total", false)]
        );
    }
}
