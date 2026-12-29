//! A table's row estimate from `information_schema.TABLES.TABLE_ROWS`.

use async_trait::async_trait;
use mysql_async::prelude::Queryable;

use crate::domain::DriverError;
use crate::drivers::RowEstimator;

use super::introspection::session_error;
use super::session::MySqlSession;

/// `TABLE_ROWS` of a base table: InnoDB's sampled estimate (exact for MyISAM), NULL for a view. MySQL 8
/// caches it for `information_schema_stats_expiry` seconds, so it may lag behind recent writes.
const ESTIMATE_SQL: &str = r"
SELECT TABLE_ROWS
FROM information_schema.TABLES
WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? AND TABLE_TYPE = 'BASE TABLE'
";

#[async_trait]
impl RowEstimator for MySqlSession {
    async fn estimated_row_count(
        &self,
        schema: &str,
        table: &str,
    ) -> Result<Option<u64>, DriverError> {
        let rows: Option<Option<u64>> = self
            .conn
            .lock()
            .await
            .exec_first(ESTIMATE_SQL, (schema, table))
            .await
            .map_err(session_error)?;
        Ok(estimate_from_table_rows(rows.flatten()))
    }
}

/// `TABLE_ROWS` as an estimate. A new InnoDB table reports 0 until its statistics are first computed, the
/// same as an empty one, so zero is not offered as an estimate.
fn estimate_from_table_rows(table_rows: Option<u64>) -> Option<u64> {
    table_rows.filter(|rows| *rows > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_has_no_estimate() {
        assert_eq!(estimate_from_table_rows(None), None);
    }

    #[test]
    fn zero_is_not_offered_as_an_estimate() {
        assert_eq!(estimate_from_table_rows(Some(0)), None);
    }

    #[test]
    fn a_positive_count_is_the_estimate() {
        assert_eq!(estimate_from_table_rows(Some(12_000)), Some(12_000));
    }
}
