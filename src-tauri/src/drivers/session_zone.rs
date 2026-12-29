//! The time zone a session shows zoned timestamps in, shared by the drivers.
//!
//! Both servers convert a zoned timestamp (`timestamptz`, `TIMESTAMP`) to the session's time zone, but only
//! PostgreSQL sends the instant itself (UTC); MySQL sends the converted local text without an offset. Either
//! way the driver needs the zone to print an offset that is right *for that instant* (daylight saving time
//! changes it during the year), and to tell the user which zone the values are in.
//!
//! `jiff` does the zone math. It reads the operating system's tz database (`/usr/share/zoneinfo` on macOS),
//! so no tz data is bundled and the app follows the system's updates.

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::{Offset, TimeZone};

const MICROS_PER_SECOND: i64 = 1_000_000;

/// A session's time zone: how to turn an instant into an offset, and the name to show.
#[derive(Debug, Clone)]
pub(crate) struct SessionZone {
    /// `None` when the zone cannot be converted with (MySQL `SYSTEM` with an unmappable abbreviation).
    zone: Option<TimeZone>,
    label: String,
}

impl PartialEq for SessionZone {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label && self.zone.is_some() == other.zone.is_some()
    }
}

impl Eq for SessionZone {}

impl SessionZone {
    /// Parses what a server reports as its zone: an IANA name (`America/Argentina/Buenos_Aires`, `UTC`), a
    /// fixed offset (`+05:30`, `-03`) or a POSIX rule (`<-03>+03`, `EST5EDT`). Anything else is rendered in UTC
    /// and says so in the label, so a value is never shown under a zone it was not converted to.
    pub(crate) fn parse(name: &str) -> Self {
        let name = name.trim();
        match Self::try_parse(name) {
            Some(zone) => Self {
                zone: Some(zone),
                label: name.to_owned(),
            },
            None => Self::unrecognized_as_utc(name),
        }
    }

    /// UTC under a label that says the server's zone was not understood.
    pub(crate) fn unrecognized_as_utc(name: &str) -> Self {
        Self {
            zone: Some(TimeZone::UTC),
            label: format!("UTC (unrecognized session zone \"{name}\")"),
        }
    }

    /// A zone that cannot convert: callers keep their values without an offset and show `label`.
    pub(crate) fn without_offset(label: String) -> Self {
        Self { zone: None, label }
    }

    /// A zone known only by an offset or name that is already resolved, under its own label.
    pub(crate) fn parse_as(name: &str, label: &str) -> Option<Self> {
        Some(Self {
            zone: Some(Self::try_parse(name.trim())?),
            label: label.to_owned(),
        })
    }

    /// The zone to show next to zoned values.
    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    /// Whether values can be given an offset.
    #[cfg(test)]
    pub(crate) fn has_offset(&self) -> bool {
        self.zone.is_some()
    }

    /// The offset (seconds east of UTC) in force at the instant `unix_micros` (microseconds since the Unix
    /// epoch). `None` when the zone cannot convert or the instant is beyond `jiff`'s range (years ±9999).
    pub(crate) fn offset_at_instant(&self, unix_micros: i64) -> Option<i32> {
        let zone = self.zone.as_ref()?;
        let instant = Timestamp::from_microsecond(unix_micros).ok()?;
        Some(zone.to_offset(instant).seconds())
    }

    /// The offset of a wall-clock reading in this zone, for sources that send the local time and no offset.
    ///
    /// During the repeated hour when daylight saving time ends the same reading happens twice; the reading
    /// alone cannot say which instant it was, so the first occurrence (the daylight saving offset) is used.
    /// A reading in the skipped hour (it cannot come from a stored instant) takes the offset in force before
    /// the gap.
    pub(crate) fn offset_for_local(
        &self,
        (year, month, day): (i16, i8, i8),
        (hour, minute, second): (i8, i8, i8),
    ) -> Option<i32> {
        let zone = self.zone.as_ref()?;
        let local = DateTime::new(year, month, day, hour, minute, second, 0).ok()?;
        let instant = zone.to_ambiguous_timestamp(local).earlier().ok()?;
        Some(zone.to_offset(instant).seconds())
    }

    /// The wall-clock reading in this zone (`2026-10-21T04:56:09.5`) of an instant written with an offset
    /// (`2026-10-21T01:56:09.500-03:00`), for servers that only take local readings. `None` when the text is
    /// not an instant with an offset or the zone cannot convert.
    pub(crate) fn local_reading(&self, instant: &str) -> Option<String> {
        let zone = self.zone.as_ref()?;
        let instant: Timestamp = instant.parse().ok()?;
        Some(zone.to_datetime(instant).to_string())
    }

    fn try_parse(name: &str) -> Option<TimeZone> {
        if let Some(seconds) = parse_fixed_offset(name) {
            return Offset::from_seconds(seconds).ok().map(TimeZone::fixed);
        }
        TimeZone::get(name)
            .or_else(|_| TimeZone::posix(&without_colons_in_abbreviation(name)))
            .ok()
    }
}

/// PostgreSQL writes the abbreviation of a half-hour zone with a colon (`<-03:30>+03:30`), which POSIX (and
/// `jiff`) does not allow inside `<…>`. The abbreviation is only a name, so the colon is dropped.
fn without_colons_in_abbreviation(posix: &str) -> String {
    let Some((quoted, rest)) = posix
        .strip_prefix('<')
        .and_then(|inner| inner.split_once('>'))
    else {
        return posix.to_owned();
    };
    format!("<{}>{rest}", quoted.replace(':', ""))
}

/// `+05:30`, `-03`, `+0530`, `-03:00:15` as seconds east of UTC.
pub(crate) fn parse_fixed_offset(text: &str) -> Option<i32> {
    let (sign, digits) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => return None,
    };
    let parts: Vec<&str> = if digits.contains(':') {
        digits.split(':').collect()
    } else if digits.len() == 2 {
        vec![digits]
    } else if digits.len() == 4 {
        vec![&digits[..2], &digits[2..]]
    } else {
        return None;
    };
    let well_formed = parts.len() <= 3
        && parts
            .iter()
            .all(|part| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit()));
    if !well_formed {
        return None;
    }
    let number = |index: usize| {
        parts
            .get(index)
            .map_or(Some(0), |part| part.parse::<i32>().ok())
    };
    let (hours, minutes, seconds) = (number(0)?, number(1)?, number(2)?);
    if hours > 24 || minutes > 59 || seconds > 59 {
        return None;
    }
    Some(sign * (hours * 3600 + minutes * 60 + seconds))
}

/// An offset as `±HH:MM`, with `:SS` only when it is not zero (zones before 1900 had them).
pub(crate) fn format_offset(seconds_east: i32) -> String {
    let sign = if seconds_east < 0 { '-' } else { '+' };
    let seconds = seconds_east.unsigned_abs();
    let hours = seconds / 3600;
    let minutes = seconds / 60 % 60;
    let rest = seconds % 60;
    if rest == 0 {
        return format!("{sign}{hours:02}:{minutes:02}");
    }
    format!("{sign}{hours:02}:{minutes:02}:{rest:02}")
}

/// `micros` moved by `offset_seconds`, `None` on overflow.
pub(crate) fn shift_micros(micros: i64, offset_seconds: i32) -> Option<i64> {
    micros.checked_add(i64::from(offset_seconds).checked_mul(MICROS_PER_SECOND)?)
}

/// Whether a statement can change the session's time zone or end a transaction that did (`SET LOCAL`),
/// judging by its first keyword. `statement` has no leading whitespace or comments. `DISCARD ALL` resets
/// session settings too, so it counts.
///
/// Known gap: a function or procedure that changes the zone itself (`SELECT set_config('TimeZone', …)`,
/// `CALL`) is not noticed, so the label and offsets stay on the old zone until the next such statement.
pub(crate) fn may_change_time_zone(statement: &str) -> bool {
    let end = statement
        .find(|character: char| !character.is_ascii_alphabetic())
        .unwrap_or(statement.len());
    let keyword = &statement[..end];
    [
        "SET", "RESET", "COMMIT", "ROLLBACK", "END", "ABORT", "DISCARD",
    ]
    .iter()
    .any(|candidate| keyword.eq_ignore_ascii_case(candidate))
}

#[cfg(test)]
mod tests {
    use super::{
        SessionZone, format_offset, may_change_time_zone, parse_fixed_offset, shift_micros,
    };

    const BUENOS_AIRES: &str = "America/Argentina/Buenos_Aires";
    // 2026-03-08 07:00:00 UTC is when New York moves to daylight saving time; 2026-11-01 06:00:00 UTC when it
    // ends.
    const NY_SPRING_FORWARD: i64 = 1_772_953_200;
    const NY_FALL_BACK: i64 = 1_793_512_800;

    fn at(zone: &SessionZone, unix_seconds: i64) -> Option<i32> {
        zone.offset_at_instant(unix_seconds * 1_000_000)
    }

    #[test]
    fn a_named_zone_has_the_offset_in_force_at_each_instant() {
        let zone = SessionZone::parse("America/New_York");

        assert_eq!(at(&zone, NY_SPRING_FORWARD - 1), Some(-5 * 3600));
        assert_eq!(at(&zone, NY_SPRING_FORWARD), Some(-4 * 3600));
        assert_eq!(at(&zone, NY_FALL_BACK - 1), Some(-4 * 3600));
        assert_eq!(at(&zone, NY_FALL_BACK), Some(-5 * 3600));
        assert_eq!(zone.label(), "America/New_York");
    }

    #[test]
    fn a_zone_without_daylight_saving_time_keeps_its_negative_offset() {
        let zone = SessionZone::parse(BUENOS_AIRES);

        assert_eq!(at(&zone, 1_800_000_000), Some(-3 * 3600));
        assert_eq!(at(&zone, 1_780_000_000), Some(-3 * 3600));
    }

    #[test]
    fn a_half_hour_zone_has_a_half_hour_offset() {
        let zone = SessionZone::parse("Asia/Kolkata");

        assert_eq!(at(&zone, 1_800_000_000), Some(5 * 3600 + 1800));
    }

    #[test]
    fn utc_has_a_zero_offset() {
        assert_eq!(at(&SessionZone::parse("UTC"), 0), Some(0));
    }

    #[test]
    fn instants_before_the_epoch_use_the_historic_offset() {
        let zone = SessionZone::parse("America/New_York");

        // 1969-07-20 is in daylight saving time.
        assert_eq!(at(&zone, -14_400_000), Some(-4 * 3600));
    }

    #[test]
    fn fixed_offsets_are_zones() {
        let india = SessionZone::parse("+05:30");
        let brazil = SessionZone::parse("-03");

        assert_eq!(at(&india, 0), Some(5 * 3600 + 1800));
        assert_eq!(at(&brazil, 0), Some(-3 * 3600));
        assert_eq!(india.label(), "+05:30");
    }

    #[test]
    fn posix_rules_from_postgres_are_zones() {
        let fixed = SessionZone::parse("<-03>+03");
        let half = SessionZone::parse("<+0530>-05:30");
        let colon = SessionZone::parse("<-03:30>+03:30");
        let rule = SessionZone::parse("EST5EDT");

        assert_eq!(at(&fixed, 0), Some(-3 * 3600));
        assert_eq!(at(&half, 0), Some(5 * 3600 + 1800));
        assert_eq!(at(&colon, 0), Some(-(3 * 3600 + 1800)));
        assert_eq!(at(&rule, NY_FALL_BACK - 1), Some(-4 * 3600));
        assert_eq!(at(&rule, NY_FALL_BACK), Some(-5 * 3600));
    }

    #[test]
    fn an_unknown_zone_is_utc_and_says_so() {
        let zone = SessionZone::parse("Mars/Olympus_Mons");

        assert_eq!(at(&zone, 0), Some(0));
        assert_eq!(
            zone.label(),
            "UTC (unrecognized session zone \"Mars/Olympus_Mons\")"
        );
    }

    #[test]
    fn a_zone_without_offset_converts_nothing() {
        let zone = SessionZone::without_offset("SYSTEM (CEST, offset unknown)".into());

        assert!(!zone.has_offset());
        assert_eq!(at(&zone, 0), None);
        assert_eq!(zone.offset_for_local((2026, 1, 1), (0, 0, 0)), None);
    }

    #[test]
    fn an_instant_with_an_offset_becomes_the_zones_wall_clock_reading() {
        let utc = SessionZone::parse("UTC");
        let paris = SessionZone::parse("Europe/Paris");

        assert_eq!(
            utc.local_reading("2026-10-21T01:56:09.500-03:00")
                .as_deref(),
            Some("2026-10-21T04:56:09.5")
        );
        assert_eq!(
            paris.local_reading("2026-07-01T10:00:00+00:00").as_deref(),
            Some("2026-07-01T12:00:00")
        );
        assert_eq!(utc.local_reading("2026-10-21T01:56:09"), None);
        assert_eq!(
            SessionZone::without_offset("unknown".into()).local_reading("2026-07-01T10:00:00Z"),
            None
        );
    }

    #[test]
    fn instants_beyond_the_supported_years_have_no_offset() {
        assert_eq!(SessionZone::parse("UTC").offset_at_instant(i64::MAX), None);
    }

    #[test]
    fn a_wall_clock_reading_gets_the_offset_of_its_date() {
        let zone = SessionZone::parse("Europe/Paris");

        assert_eq!(
            zone.offset_for_local((2026, 7, 1), (12, 0, 0)),
            Some(2 * 3600)
        );
        assert_eq!(zone.offset_for_local((2026, 1, 1), (12, 0, 0)), Some(3600));
    }

    #[test]
    fn a_repeated_wall_clock_reading_takes_the_first_occurrence() {
        let zone = SessionZone::parse("Europe/Paris");

        // 2026-10-25 02:30 happens twice: at +02:00 and then at +01:00.
        assert_eq!(
            zone.offset_for_local((2026, 10, 25), (2, 30, 0)),
            Some(2 * 3600)
        );
    }

    #[test]
    fn a_wall_clock_reading_in_the_skipped_hour_takes_an_offset_next_to_the_gap() {
        let zone = SessionZone::parse("Europe/Paris");

        assert!(matches!(
            zone.offset_for_local((2026, 3, 29), (2, 30, 0)),
            Some(3600 | 7200)
        ));
    }

    #[test]
    fn parses_fixed_offsets() {
        assert_eq!(parse_fixed_offset("+00:00"), Some(0));
        assert_eq!(parse_fixed_offset("-03:30"), Some(-(3 * 3600 + 1800)));
        assert_eq!(parse_fixed_offset("+0530"), Some(5 * 3600 + 1800));
        assert_eq!(parse_fixed_offset("+13"), Some(13 * 3600));
        assert_eq!(parse_fixed_offset("-00:13:35"), Some(-(13 * 60 + 35)));
    }

    #[test]
    fn rejects_text_that_is_not_an_offset() {
        for text in [
            "", "UTC", "+", "+5", "+05:3", "+99:00", "+05:60", "05:30", "+aa:bb",
        ] {
            assert_eq!(parse_fixed_offset(text), None, "{text}");
        }
    }

    #[test]
    fn formats_offsets_with_seconds_only_when_present() {
        assert_eq!(format_offset(0), "+00:00");
        assert_eq!(format_offset(-3 * 3600), "-03:00");
        assert_eq!(format_offset(5 * 3600 + 1800), "+05:30");
        assert_eq!(format_offset(-(13 * 60 + 35)), "-00:13:35");
    }

    #[test]
    fn shifting_micros_reports_overflow() {
        assert_eq!(shift_micros(1, 3600), Some(3_600_000_001));
        assert_eq!(shift_micros(i64::MAX, 1), None);
    }

    #[test]
    fn statements_that_may_change_the_zone_are_recognized_by_their_first_keyword() {
        for sql in [
            "SET TIME ZONE 'UTC'",
            "set time_zone = '+01:00'",
            "RESET TimeZone",
            "COMMIT",
            "rollback;",
            "END",
            "ABORT",
            "DISCARD ALL",
        ] {
            assert!(may_change_time_zone(sql), "{sql}");
        }
    }

    #[test]
    fn other_statements_do_not_refresh_the_zone() {
        for sql in [
            "SELECT 1",
            "settings",
            "INSERT INTO t VALUES (1)",
            "",
            "(SELECT 1)",
        ] {
            assert!(!may_change_time_zone(sql), "{sql}");
        }
    }
}
