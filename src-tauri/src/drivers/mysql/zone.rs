//! The MySQL session's time zone: what `time_zone` and `system_time_zone` say, as a [`SessionZone`].
//!
//! MySQL converts a `TIMESTAMP` to the session's `time_zone` before sending it and does not say which zone
//! that was, so the driver asks once (and again after `SET`) and converts the wall-clock reading back to an
//! offset. `time_zone` is `SYSTEM` (the server's `system_time_zone`), an offset (`+05:30`) or a named zone
//! (`Europe/Paris`, only when the server has its tz tables loaded).

use crate::drivers::session_zone::{SessionZone, parse_fixed_offset};

/// `SYSTEM` means the operating system's zone of the server, which MySQL reports as the abbreviation the C
/// library gave it (`UTC`, `-03`, `CEST`, `CET`). Only what is unambiguous is mapped: UTC and its aliases,
/// numeric offsets and full zone names. An abbreviation names a family of offsets (`CET` is +01:00 in winter
/// and the same server may be at +02:00 in summer), so it keeps the values without an offset instead of
/// guessing one.
const SYSTEM: &str = "SYSTEM";

pub(super) fn resolve(session_time_zone: &str, system_time_zone: &str) -> SessionZone {
    let session_time_zone = session_time_zone.trim();
    if session_time_zone.eq_ignore_ascii_case(SYSTEM) {
        return resolve_system(system_time_zone.trim());
    }
    SessionZone::parse_as(session_time_zone, session_time_zone).unwrap_or_else(|| {
        SessionZone::without_offset(format!(
            "{session_time_zone} (unrecognized, offset unknown)"
        ))
    })
}

fn resolve_system(system_time_zone: &str) -> SessionZone {
    let is_utc = ["UTC", "GMT", "Z", "Etc/UTC", "Etc/GMT"]
        .iter()
        .any(|alias| system_time_zone.eq_ignore_ascii_case(alias));
    let mapped = if is_utc {
        SessionZone::parse_as("UTC", "UTC")
    } else if parse_fixed_offset(system_time_zone).is_some() || system_time_zone.contains('/') {
        SessionZone::parse_as(system_time_zone, system_time_zone)
    } else {
        None
    };
    mapped.unwrap_or_else(|| {
        SessionZone::without_offset(format!("{SYSTEM} ({system_time_zone}, offset unknown)"))
    })
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn an_offset_is_a_fixed_zone() {
        let zone = resolve("+05:30", "UTC");

        assert_eq!(zone.label(), "+05:30");
        assert_eq!(zone.offset_for_local((2026, 1, 1), (0, 0, 0)), Some(19_800));
    }

    #[test]
    fn a_negative_offset_is_a_fixed_zone() {
        let zone = resolve("-03:00", "UTC");

        assert_eq!(
            zone.offset_for_local((2026, 7, 1), (0, 0, 0)),
            Some(-10_800)
        );
    }

    #[test]
    fn a_named_zone_follows_daylight_saving_time() {
        let zone = resolve("Europe/Paris", "UTC");

        assert_eq!(zone.label(), "Europe/Paris");
        assert_eq!(zone.offset_for_local((2026, 7, 1), (12, 0, 0)), Some(7200));
        assert_eq!(zone.offset_for_local((2026, 1, 1), (12, 0, 0)), Some(3600));
    }

    #[test]
    fn system_with_utc_is_utc() {
        for system in ["UTC", "GMT", "Etc/UTC"] {
            let zone = resolve("SYSTEM", system);

            assert_eq!(zone.label(), "UTC", "{system}");
            assert_eq!(zone.offset_for_local((2026, 7, 1), (0, 0, 0)), Some(0));
        }
    }

    #[test]
    fn system_with_a_numeric_abbreviation_is_that_offset() {
        let zone = resolve("SYSTEM", "-03");

        assert_eq!(zone.label(), "-03");
        assert_eq!(
            zone.offset_for_local((2026, 7, 1), (0, 0, 0)),
            Some(-10_800)
        );
    }

    #[test]
    fn system_with_a_full_zone_name_is_that_zone() {
        let zone = resolve("SYSTEM", "America/Sao_Paulo");

        assert_eq!(
            zone.offset_for_local((2026, 7, 1), (0, 0, 0)),
            Some(-10_800)
        );
    }

    #[test]
    fn system_with_an_ambiguous_abbreviation_has_no_offset() {
        for system in ["CEST", "CET", "EST", "PST"] {
            let zone = resolve("SYSTEM", system);

            assert!(!zone.has_offset(), "{system}");
            assert_eq!(zone.label(), format!("SYSTEM ({system}, offset unknown)"));
        }
    }

    #[test]
    fn system_is_recognized_in_any_case() {
        assert_eq!(resolve("system", "UTC").label(), "UTC");
    }

    #[test]
    fn an_unknown_named_zone_has_no_offset() {
        let zone = resolve("Mars/Olympus_Mons", "UTC");

        assert!(!zone.has_offset());
        assert_eq!(
            zone.label(),
            "Mars/Olympus_Mons (unrecognized, offset unknown)"
        );
    }
}
