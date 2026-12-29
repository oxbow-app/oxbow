//! A table's row estimate from `pg_class.reltuples`, what the planner itself uses.

use async_trait::async_trait;

use crate::domain::DriverError;
use crate::drivers::RowEstimator;

use super::errors::{self, Phase};
use super::session::PostgresSession;

/// `reltuples` of a plain, partitioned or materialized table; nothing for a view or a missing table.
/// `ANALYZE`, `VACUUM` and `CREATE INDEX` keep it up to date.
const ESTIMATE_SQL: &str = r"
SELECT c.reltuples::float8
FROM pg_catalog.pg_class c
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p', 'm')
";

#[async_trait]
impl RowEstimator for PostgresSession {
    async fn estimated_row_count(
        &self,
        schema: &str,
        table: &str,
    ) -> Result<Option<u64>, DriverError> {
        let to_driver_error =
            |error: tokio_postgres::Error| errors::map_error(&error, Phase::Session);
        let row = self
            .client
            .query_opt(ESTIMATE_SQL, &[&schema, &table])
            .await
            .map_err(to_driver_error)?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(estimate_from_reltuples(
            row.try_get(0).map_err(to_driver_error)?,
        ))
    }
}

/// `reltuples` as a row estimate. Since PostgreSQL 14 it is -1 for a table never vacuumed or analyzed (and
/// for a partitioned parent, whose rows live in its partitions); before 14 such a table showed 0, which an
/// empty table shows too, so neither negative nor zero is offered as an estimate.
fn estimate_from_reltuples(reltuples: f64) -> Option<u64> {
    if !reltuples.is_finite() || reltuples < 1.0 {
        return None;
    }
    // Statistics can be fractional; a float-to-int `as` saturates, so even an absurd value cannot wrap.
    Some(reltuples.round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_never_analyzed_table_has_no_estimate() {
        assert_eq!(estimate_from_reltuples(-1.0), None);
    }

    #[test]
    fn zero_is_not_offered_as_an_estimate() {
        assert_eq!(estimate_from_reltuples(0.0), None);
    }

    #[test]
    fn a_fractional_estimate_is_rounded() {
        assert_eq!(estimate_from_reltuples(12_345.6), Some(12_346));
    }

    #[test]
    fn a_non_finite_estimate_is_dropped() {
        assert_eq!(estimate_from_reltuples(f64::NAN), None);
    }
}
