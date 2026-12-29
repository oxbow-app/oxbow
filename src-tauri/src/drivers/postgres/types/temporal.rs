//! Dates, times, timestamps and intervals from PostgreSQL's binary format to ISO 8601 text.
//!
//! PostgreSQL sends them as integers counted from 2000-01-01 (days for `date`, microseconds for the rest).
//! Converting with integer arithmetic keeps microsecond precision and never applies a local time zone.
//! Years outside 0001..=9999 use ISO 8601's expanded form (`-0044`, `+10000`); year `0000` is 1 BC.

use super::{DecodeError, take};
use crate::drivers::session_zone::{SessionZone, format_offset, shift_micros};

const MICROS_PER_SECOND: i64 = 1_000_000;
const MICROS_PER_MINUTE: i64 = 60 * MICROS_PER_SECOND;
const MICROS_PER_HOUR: i64 = 60 * MICROS_PER_MINUTE;
const MICROS_PER_DAY: i64 = 24 * MICROS_PER_HOUR;
/// Days from the Unix epoch (1970-01-01) to the PostgreSQL epoch (2000-01-01).
const POSTGRES_EPOCH_DAYS: i64 = 10_957;

/// `date`: days since 2000-01-01, as `YYYY-MM-DD`.
pub(super) fn format_date(days: i32) -> String {
    match days {
        i32::MAX => "infinity".to_owned(),
        i32::MIN => "-infinity".to_owned(),
        _ => format_civil_date(i64::from(days)),
    }
}

/// `time`: microseconds since midnight, as `HH:MM:SS[.ffffff]`.
pub(super) fn format_time(micros: i64) -> String {
    let hours = micros / MICROS_PER_HOUR;
    let minutes = micros / MICROS_PER_MINUTE % 60;
    let seconds = micros / MICROS_PER_SECOND % 60;
    let mut text = format!("{hours:02}:{minutes:02}:{seconds:02}");
    push_fraction(&mut text, micros % MICROS_PER_SECOND);
    text
}

/// `timetz`: microseconds since midnight plus the zone in seconds *west* of UTC, as `HH:MM:SS[.ffffff]±HH:MM`.
pub(super) fn format_timetz(mut raw: &[u8]) -> Result<String, DecodeError> {
    let micros = i64::from_be_bytes(take(&mut raw)?);
    let seconds_west = i32::from_be_bytes(take(&mut raw)?);
    if !raw.is_empty() {
        return Err("timetz value has trailing bytes".into());
    }
    let seconds_east = seconds_west.checked_neg().ok_or("invalid timetz offset")?;
    Ok(format!(
        "{}{}",
        format_time(micros),
        format_offset(seconds_east)
    ))
}

/// `timestamp`: microseconds since 2000-01-01 00:00:00, as `YYYY-MM-DDTHH:MM:SS[.ffffff]`.
pub(super) fn format_timestamp(micros: i64) -> String {
    match micros {
        i64::MAX => "infinity".to_owned(),
        i64::MIN => "-infinity".to_owned(),
        _ => format!(
            "{}T{}",
            format_civil_date(micros.div_euclid(MICROS_PER_DAY)),
            format_time(micros.rem_euclid(MICROS_PER_DAY))
        ),
    }
}

/// `timestamptz`: microseconds since 2000-01-01 00:00:00 UTC, as `YYYY-MM-DDTHH:MM:SS[.ffffff]±HH:MM` in the
/// session's zone, with the offset in force at that instant (so it changes with daylight saving time).
///
/// An instant the zone library cannot convert (beyond year 9999) is shown in UTC, which is still correct.
pub(super) fn format_timestamptz(micros: i64, zone: &SessionZone) -> String {
    if matches!(micros, i64::MAX | i64::MIN) {
        return format_timestamp(micros);
    }
    let offset = micros
        .checked_add(POSTGRES_EPOCH_DAYS * MICROS_PER_DAY)
        .and_then(|unix_micros| zone.offset_at_instant(unix_micros))
        .unwrap_or(0);
    match shift_micros(micros, offset) {
        Some(local) => format!("{}{}", format_timestamp(local), format_offset(offset)),
        None => format!("{}{}", format_timestamp(micros), format_offset(0)),
    }
}

/// `interval` (microseconds, days, months) as an ISO 8601 duration, the same text PostgreSQL prints with
/// `IntervalStyle = iso_8601` (`P1Y2M3DT4H5M6.5S`, `PT0S`). Each part keeps its own sign.
pub(super) fn format_interval(mut raw: &[u8]) -> Result<String, DecodeError> {
    let micros = i64::from_be_bytes(take(&mut raw)?);
    let days = i32::from_be_bytes(take(&mut raw)?);
    let months = i32::from_be_bytes(take(&mut raw)?);
    if !raw.is_empty() {
        return Err("interval value has trailing bytes".into());
    }

    if (micros, days, months) == (i64::MAX, i32::MAX, i32::MAX) {
        return Ok("infinity".to_owned());
    }
    if (micros, days, months) == (i64::MIN, i32::MIN, i32::MIN) {
        return Ok("-infinity".to_owned());
    }
    if (micros, days, months) == (0, 0, 0) {
        return Ok("PT0S".to_owned());
    }

    let mut text = String::from("P");
    push_part(&mut text, i64::from(months / 12), 'Y');
    push_part(&mut text, i64::from(months % 12), 'M');
    push_part(&mut text, i64::from(days), 'D');
    if micros == 0 {
        return Ok(text);
    }
    text.push('T');
    push_part(&mut text, micros / MICROS_PER_HOUR, 'H');
    push_part(&mut text, micros / MICROS_PER_MINUTE % 60, 'M');
    let second_micros = micros % MICROS_PER_MINUTE;
    if second_micros != 0 {
        if second_micros < 0 {
            text.push('-');
        }
        let second_micros = second_micros.abs();
        text.push_str(&(second_micros / MICROS_PER_SECOND).to_string());
        push_fraction(&mut text, second_micros % MICROS_PER_SECOND);
        text.push('S');
    }
    Ok(text)
}

fn push_part(text: &mut String, value: i64, designator: char) {
    if value == 0 {
        return;
    }
    text.push_str(&value.to_string());
    text.push(designator);
}

/// Appends `.ffffff` without trailing zeros, as PostgreSQL does; nothing for whole seconds.
fn push_fraction(text: &mut String, micros: i64) {
    if micros == 0 {
        return;
    }
    let digits = format!("{micros:06}");
    text.push('.');
    text.push_str(digits.trim_end_matches('0'));
}

/// Days since 2000-01-01 as `YYYY-MM-DD` (proleptic Gregorian calendar).
fn format_civil_date(postgres_days: i64) -> String {
    let (year, month, day) = civil_from_unix_days(postgres_days + POSTGRES_EPOCH_DAYS);
    format!("{}-{month:02}-{day:02}", format_year(year))
}

fn format_year(year: i64) -> String {
    match year {
        0..=9999 => format!("{year:04}"),
        ..0 => format!("-{:04}", year.unsigned_abs()),
        _ => format!("+{year}"),
    }
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 to (year, month, day).
fn civil_from_unix_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use crate::drivers::session_zone::SessionZone;

    use super::{
        MICROS_PER_DAY, MICROS_PER_HOUR, MICROS_PER_MINUTE, MICROS_PER_SECOND, format_date,
        format_interval, format_time, format_timestamp, format_timestamptz, format_timetz,
    };

    fn interval(micros: i64, days: i32, months: i32) -> Vec<u8> {
        [
            micros.to_be_bytes().as_slice(),
            &days.to_be_bytes(),
            &months.to_be_bytes(),
        ]
        .concat()
    }

    fn timetz(micros: i64, seconds_west: i32) -> Vec<u8> {
        [micros.to_be_bytes().as_slice(), &seconds_west.to_be_bytes()].concat()
    }

    #[test]
    fn formats_the_postgres_epoch_date() {
        assert_eq!(format_date(0), "2000-01-01");
    }

    #[test]
    fn formats_dates_after_and_before_the_epoch() {
        assert_eq!(format_date(9790), "2026-10-21");
        assert_eq!(format_date(-1), "1999-12-31");
        assert_eq!(format_date(60), "2000-03-01");
    }

    #[test]
    fn formats_a_leap_day() {
        assert_eq!(format_date(59), "2000-02-29");
    }

    #[test]
    fn formats_years_outside_four_digits_in_expanded_form() {
        // 0001-01-01 is 730119 days before 2000-01-01.
        assert_eq!(format_date(-730_119), "0001-01-01");
        assert_eq!(format_date(-730_120), "0000-12-31");
        assert_eq!(format_date(-730_120 - 366), "-0001-12-31");
        assert_eq!(format_date(2_921_940), "+10000-01-01");
    }

    #[test]
    fn formats_infinite_dates() {
        assert_eq!(format_date(i32::MAX), "infinity");
        assert_eq!(format_date(i32::MIN), "-infinity");
    }

    #[test]
    fn formats_time_without_fraction_for_whole_seconds() {
        assert_eq!(
            format_time(13 * MICROS_PER_HOUR + 5 * MICROS_PER_MINUTE + 9 * MICROS_PER_SECOND),
            "13:05:09"
        );
    }

    #[test]
    fn formats_time_fraction_without_trailing_zeros() {
        assert_eq!(format_time(MICROS_PER_SECOND + 120_000), "00:00:01.12");
        assert_eq!(format_time(1), "00:00:00.000001");
    }

    #[test]
    fn formats_the_end_of_day_time() {
        assert_eq!(format_time(MICROS_PER_DAY), "24:00:00");
    }

    #[test]
    fn formats_timetz_with_the_offset_east_of_utc() {
        let raw = timetz(MICROS_PER_HOUR, 3 * 3600);

        assert_eq!(format_timetz(&raw).unwrap(), "01:00:00-03:00");
    }

    #[test]
    fn formats_timetz_offsets_with_seconds() {
        let raw = timetz(0, -(5 * 3600 + 30 * 60 + 15));

        assert_eq!(format_timetz(&raw).unwrap(), "00:00:00+05:30:15");
    }

    #[test]
    fn rejects_a_truncated_timetz() {
        assert!(format_timetz(&[0; 10]).is_err());
    }

    #[test]
    fn formats_timestamp_as_iso_8601() {
        let micros = 9790 * MICROS_PER_DAY
            + MICROS_PER_HOUR
            + 56 * MICROS_PER_MINUTE
            + 9 * MICROS_PER_SECOND
            + 500_000;

        assert_eq!(format_timestamp(micros), "2026-10-21T01:56:09.5");
    }

    #[test]
    fn formats_timestamps_before_the_epoch() {
        assert_eq!(format_timestamp(-1), "1999-12-31T23:59:59.999999");
    }

    fn zone(name: &str) -> SessionZone {
        SessionZone::parse(name)
    }

    /// Microseconds since 2000-01-01 UTC of a UTC civil time given as days since the epoch plus a time.
    fn utc_micros(days: i64, hours: i64, minutes: i64) -> i64 {
        days * MICROS_PER_DAY + hours * MICROS_PER_HOUR + minutes * MICROS_PER_MINUTE
    }

    #[test]
    fn formats_timestamptz_in_utc_with_offset() {
        assert_eq!(
            format_timestamptz(0, &zone("UTC")),
            "2000-01-01T00:00:00+00:00"
        );
    }

    #[test]
    fn formats_timestamptz_in_a_negative_offset_zone() {
        // 2026-10-21 04:56:09 UTC is 01:56:09 in Buenos Aires.
        let micros = 9790 * MICROS_PER_DAY
            + 4 * MICROS_PER_HOUR
            + 56 * MICROS_PER_MINUTE
            + 9 * MICROS_PER_SECOND;

        assert_eq!(
            format_timestamptz(micros, &zone("America/Argentina/Buenos_Aires")),
            "2026-10-21T01:56:09-03:00"
        );
    }

    #[test]
    fn formats_timestamptz_fractional_seconds_in_the_session_zone() {
        let micros = 9790 * MICROS_PER_DAY + 4 * MICROS_PER_HOUR + 500_000;

        assert_eq!(
            format_timestamptz(micros, &zone("America/Argentina/Buenos_Aires")),
            "2026-10-21T01:00:00.5-03:00"
        );
    }

    #[test]
    fn formats_timestamptz_in_a_half_hour_zone() {
        assert_eq!(
            format_timestamptz(0, &zone("Asia/Kolkata")),
            "2000-01-01T05:30:00+05:30"
        );
        assert_eq!(
            format_timestamptz(0, &zone("+05:30")),
            "2000-01-01T05:30:00+05:30"
        );
    }

    #[test]
    fn timestamptz_across_the_day_boundary_changes_the_date() {
        assert_eq!(
            format_timestamptz(-1, &zone("America/Argentina/Buenos_Aires")),
            "1999-12-31T20:59:59.999999-03:00"
        );
    }

    #[test]
    fn timestamptz_offset_follows_daylight_saving_time_each_way() {
        let new_york = zone("America/New_York");
        // New York: spring forward 2026-03-08 07:00 UTC, fall back 2026-11-01 06:00 UTC.
        let spring = utc_micros(9_563, 7, 0);
        let fall = utc_micros(9_801, 6, 0);

        assert_eq!(
            format_timestamptz(spring - 1, &new_york),
            "2026-03-08T01:59:59.999999-05:00"
        );
        assert_eq!(
            format_timestamptz(spring, &new_york),
            "2026-03-08T03:00:00-04:00"
        );
        assert_eq!(
            format_timestamptz(fall - 1, &new_york),
            "2026-11-01T01:59:59.999999-04:00"
        );
        assert_eq!(
            format_timestamptz(fall, &new_york),
            "2026-11-01T01:00:00-05:00"
        );
    }

    #[test]
    fn timestamptz_in_an_unrecognized_zone_is_utc() {
        assert_eq!(
            format_timestamptz(0, &zone("Mars/Olympus_Mons")),
            "2000-01-01T00:00:00+00:00"
        );
    }

    #[test]
    fn timestamptz_beyond_the_zone_library_range_stays_in_utc() {
        let far = format_timestamptz(i64::MAX - 1, &zone("America/New_York"));

        assert!(far.ends_with("+00:00"), "{far}");
    }

    #[test]
    fn formats_infinite_timestamps_without_offset() {
        assert_eq!(format_timestamp(i64::MAX), "infinity");
        assert_eq!(format_timestamptz(i64::MIN, &zone("UTC")), "-infinity");
    }

    #[test]
    fn formats_an_interval_with_every_part() {
        let raw = interval(
            4 * MICROS_PER_HOUR + 5 * MICROS_PER_MINUTE + 6 * MICROS_PER_SECOND + 500_000,
            3,
            14,
        );

        assert_eq!(format_interval(&raw).unwrap(), "P1Y2M3DT4H5M6.5S");
    }

    #[test]
    fn formats_a_zero_interval() {
        assert_eq!(format_interval(&interval(0, 0, 0)).unwrap(), "PT0S");
    }

    #[test]
    fn keeps_the_sign_of_each_interval_part() {
        let raw = interval(-MICROS_PER_SECOND - 250_000, 1, 0);

        assert_eq!(format_interval(&raw).unwrap(), "P1DT-1.25S");
    }

    #[test]
    fn formats_infinite_intervals() {
        let raw = interval(i64::MAX, i32::MAX, i32::MAX);

        assert_eq!(format_interval(&raw).unwrap(), "infinity");
    }
}
