//! MySQL, MariaDB and SQLite name a table in a plan by the alias the statement gave it. The table behind
//! an alias is read back from the statement's words.

use crate::domain::EngineKind;
use crate::sql::named_words;

/// Words that can sit right before an alias without being the table it names.
const NOT_TABLES: [&str; 12] = [
    "from",
    "join",
    "inner",
    "left",
    "right",
    "full",
    "cross",
    "outer",
    "natural",
    "straight_join",
    "update",
    "into",
];
/// A table is only named after one of these.
const TABLE_CLAUSES: [&str; 4] = ["from", "join", "update", "into"];

/// The table `alias` stands for in `sql` (`plan_orders` for `o` in `FROM plan_orders o` or
/// `FROM plan_orders AS o`); `None` when `alias` is not an alias there, so it may be the table's own name.
/// A guess from the words alone: the caller looks the table up before trusting it.
pub fn table_of_alias(engine: EngineKind, sql: &str, alias: &str) -> Option<String> {
    let words = named_words(engine, sql);
    words.iter().enumerate().find_map(|(position, word)| {
        if !word.eq_ignore_ascii_case(alias) {
            return None;
        }
        let before = words.get(..position)?;
        let before = match before.split_last() {
            Some((last, rest)) if last.eq_ignore_ascii_case("as") => rest,
            _ => before,
        };
        let (table, earlier) = before.split_last()?;
        let is_keyword = NOT_TABLES
            .iter()
            .any(|keyword| table.eq_ignore_ascii_case(keyword));
        // Right after the clause, or one word later when the table is qualified (`FROM shop.orders o`).
        let after_clause = earlier.iter().rev().take(2).any(|word| {
            TABLE_CLAUSES
                .iter()
                .any(|clause| word.eq_ignore_ascii_case(clause))
        });
        (!is_keyword && after_clause).then(|| (*table).to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MY: EngineKind = EngineKind::MySql;

    #[test]
    fn an_alias_names_the_table_before_it() {
        let sql =
            "SELECT c.name FROM plan_orders o JOIN `plan_customers` AS c ON c.id = o.customer_id";
        assert_eq!(table_of_alias(MY, sql, "o").as_deref(), Some("plan_orders"));
        assert_eq!(
            table_of_alias(MY, sql, "c").as_deref(),
            Some("plan_customers")
        );
    }

    #[test]
    fn a_table_used_by_its_own_name_has_no_alias() {
        let sql = "SELECT * FROM plan_orders WHERE status = 'paid'";
        assert_eq!(table_of_alias(MY, sql, "plan_orders"), None);
        let joined = "SELECT * FROM a JOIN plan_orders ON a.id = plan_orders.id";
        assert_eq!(table_of_alias(MY, joined, "plan_orders"), None);
    }

    #[test]
    fn a_qualified_table_keeps_its_last_name() {
        let sql = "SELECT * FROM shop.plan_orders o";
        assert_eq!(table_of_alias(MY, sql, "o").as_deref(), Some("plan_orders"));
    }

    #[test]
    fn a_column_alias_before_from_is_not_a_table() {
        let sql = "SELECT total o FROM plan_orders";
        assert_eq!(table_of_alias(MY, sql, "o"), None);
    }

    #[test]
    fn a_column_before_a_table_name_in_a_condition_is_not_its_table() {
        let sql =
            "SELECT * FROM a JOIN plan_orders ON a.id = plan_orders.id AND plan_orders.total > 5";
        assert_eq!(table_of_alias(MY, sql, "plan_orders"), None);
    }
}
