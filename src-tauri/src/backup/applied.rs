/// The most entries the list keeps; what ran after that is only counted.
const MAX_ENTRIES: usize = 300;

/// The longest an entry's text is.
const MAX_EXCERPT: usize = 80;

/// What a restore has run so far, for the engines that cannot undo it: one line per statement, with a run
/// of statements that start alike (the `INSERT`s of one table) as a single line and a count.
#[derive(Debug, Default)]
pub struct Applied {
    entries: Vec<(String, u64)>,
    /// Statements past [`MAX_ENTRIES`].
    more: u64,
}

impl Applied {
    pub fn record(&mut self, statement: &str) {
        let excerpt = excerpt(statement);
        if let Some((last, count)) = self.entries.last_mut()
            && *last == excerpt
        {
            *count += 1;
            return;
        }
        if self.entries.len() == MAX_ENTRIES {
            self.more += 1;
            return;
        }
        self.entries.push((excerpt, 1));
    }

    /// The lines, in the order the statements ran.
    pub fn into_lines(self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .entries
            .into_iter()
            .map(|(excerpt, count)| match count {
                1 => excerpt,
                _ => format!("{excerpt} ({count} statements)"),
            })
            .collect();
        if self.more > 0 {
            lines.push(format!("…and {} more statements", self.more));
        }
        lines
    }
}

/// How a statement starts, enough to tell which object it is about: its first line of SQL up to the first
/// parenthesis (`CREATE TABLE "orders"`, `INSERT INTO "orders"`), without the comments above it.
pub fn excerpt(statement: &str) -> String {
    let line = statement
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("--") && !line.starts_with('#'))
        .unwrap_or_default();
    let head = line.split('(').next().unwrap_or(line).trim_end();
    let head = if head.is_empty() { line } else { head };
    match head.char_indices().nth(MAX_EXCERPT) {
        Some((end, _)) => format!("{}…", &head[..end]),
        None => head.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_excerpt_names_the_object_not_its_body() {
        assert_eq!(
            excerpt("-- Rows of orders\nINSERT INTO \"orders\" (\"id\") VALUES\n(1),\n(2)"),
            "INSERT INTO \"orders\""
        );
        assert_eq!(
            excerpt("CREATE TABLE `a` (\n  `id` int\n)"),
            "CREATE TABLE `a`"
        );
        assert_eq!(excerpt("SET NAMES utf8mb4"), "SET NAMES utf8mb4");
    }

    #[test]
    fn a_long_excerpt_is_cut_at_a_character() {
        let statement = format!("COMMENT ON TABLE t IS '{}'", "ñ".repeat(200));

        let cut = excerpt(&statement);

        assert_eq!(cut.chars().count(), MAX_EXCERPT + 1);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn statements_that_start_alike_in_a_row_share_a_line() {
        let mut applied = Applied::default();
        applied.record("CREATE TABLE a (id int)");
        applied.record("INSERT INTO a (id) VALUES (1)");
        applied.record("INSERT INTO a (id) VALUES (2)");
        applied.record("CREATE TABLE b (id int)");

        assert_eq!(
            applied.into_lines(),
            [
                "CREATE TABLE a",
                "INSERT INTO a (2 statements)",
                "CREATE TABLE b"
            ]
        );
    }

    #[test]
    fn a_very_long_list_ends_with_a_count() {
        let mut applied = Applied::default();
        for index in 0..MAX_ENTRIES + 5 {
            applied.record(&format!("CREATE TABLE t{index} (id int)"));
        }

        let lines = applied.into_lines();

        assert_eq!(lines.len(), MAX_ENTRIES + 1);
        assert_eq!(lines.last().unwrap(), "…and 5 more statements");
    }
}
