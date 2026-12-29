//! Dates and timestamps ordered in time.

use std::cmp::Ordering;

/// A `Date`, `Timestamp` or `TimestampTz` cell, read from its ISO 8601 text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Moment<'a> {
    /// PostgreSQL's `-infinity`.
    Before,
    /// A zoned timestamp, as the instant it names: `10:00+02:00` comes before `09:00+00:00`.
    Instant { at: jiff::Timestamp, text: &'a str },
    /// A date or a timestamp without zone (or a zoned one out of range), by its signed year and then its text,
    /// so expanded years (`-0044`, `+10000`) sort in time too.
    Local { year: i64, rest: &'a str },
    /// PostgreSQL's `infinity`.
    After,
}

impl<'a> Moment<'a> {
    /// A date or a timestamp without zone.
    pub(super) fn local(text: &'a str) -> Self {
        Self::infinite(text).unwrap_or_else(|| Self::by_year(text))
    }

    /// A timestamp with an offset.
    pub(super) fn zoned(text: &'a str) -> Self {
        if let Some(infinite) = Self::infinite(text) {
            return infinite;
        }
        text.parse::<jiff::Timestamp>()
            .map_or_else(|_| Self::by_year(text), |at| Moment::Instant { at, text })
    }

    pub(super) fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Moment::Instant { at: a, .. }, Moment::Instant { at: b, .. }) => a.cmp(b),
            (Moment::Local { year: a, rest: ar }, Moment::Local { year: b, rest: br }) => {
                a.cmp(b).then_with(|| ar.cmp(br))
            }
            // A zoned timestamp next to a local one (only in a column of mixed types): by their text.
            (Moment::Instant { text, .. }, Moment::Local { .. }) => {
                Self::by_year(text).compare(other)
            }
            (Moment::Local { .. }, Moment::Instant { text, .. }) => {
                self.compare(&Self::by_year(text))
            }
            _ => self.rank().cmp(&other.rank()),
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Moment::Before => 0,
            Moment::Instant { .. } | Moment::Local { .. } => 1,
            Moment::After => 2,
        }
    }

    fn infinite(text: &str) -> Option<Self> {
        if text.eq_ignore_ascii_case("infinity") {
            return Some(Moment::After);
        }
        if text.eq_ignore_ascii_case("-infinity") {
            return Some(Moment::Before);
        }
        None
    }

    /// Splits the leading `[+-]YYYY` from the rest; text with no year keeps year 0 and sorts by its text.
    fn by_year(text: &'a str) -> Self {
        let (negative, unsigned) = match text.as_bytes().first() {
            Some(b'-') => (true, &text[1..]),
            Some(b'+') => (false, &text[1..]),
            _ => (false, text),
        };
        let digits = unsigned
            .bytes()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        let Ok(year) = unsigned[..digits].parse::<i64>() else {
            return Moment::Local {
                year: 0,
                rest: text,
            };
        };
        Moment::Local {
            year: if negative { -year } else { year },
            rest: &unsigned[digits..],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoned_timestamps_compare_as_instants() {
        let earlier = Moment::zoned("2026-10-21T10:00:00+02:00");
        let later = Moment::zoned("2026-10-21T09:00:00+00:00");
        assert_eq!(earlier.compare(&later), Ordering::Less);
    }

    #[test]
    fn local_values_compare_by_signed_year_then_text() {
        let ordered = [
            Moment::local("-infinity"),
            Moment::local("-0044-03-15"),
            Moment::local("0000-01-01"),
            Moment::local("2026-01-02"),
            Moment::local("2026-01-02T00:00:01"),
            Moment::local("+10000-01-01"),
            Moment::local("infinity"),
        ];
        for pair in ordered.windows(2) {
            assert_eq!(pair[0].compare(&pair[1]), Ordering::Less, "{pair:?}");
        }
    }

    #[test]
    fn fractional_seconds_order_after_whole_ones() {
        assert_eq!(
            Moment::zoned("2026-10-21T10:00:00+00:00")
                .compare(&Moment::zoned("2026-10-21T10:00:00.5+00:00")),
            Ordering::Less
        );
    }
}
