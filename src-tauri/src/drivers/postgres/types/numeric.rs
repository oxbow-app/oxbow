//! `numeric` from PostgreSQL's binary format to its exact canonical text.
//!
//! The wire format is a header (`ndigits`, `weight`, `sign`, `dscale`, all 16-bit) followed by `ndigits`
//! base-10000 digits. Digit `i` is worth `10000^(weight - i)`; `dscale` is the number of decimal digits
//! after the point. Rendering it ourselves keeps every digit; no float or decimal crate is involved.

use super::{DecodeError, take};

const POSITIVE: u16 = 0x0000;
const NEGATIVE: u16 = 0x4000;
const NAN: u16 = 0xC000;
const POSITIVE_INFINITY: u16 = 0xD000;
const NEGATIVE_INFINITY: u16 = 0xF000;
const MAX_DIGIT: i16 = 9999;

/// Renders a binary `numeric` the way PostgreSQL prints it (`-12.3400`, `NaN`, `Infinity`).
pub(super) fn format(mut raw: &[u8]) -> Result<String, DecodeError> {
    let digit_count = i16::from_be_bytes(take(&mut raw)?);
    let weight = i16::from_be_bytes(take(&mut raw)?);
    let sign = u16::from_be_bytes(take(&mut raw)?);
    let scale = u16::from_be_bytes(take(&mut raw)?);

    match sign {
        NAN => return Ok("NaN".to_owned()),
        POSITIVE_INFINITY => return Ok("Infinity".to_owned()),
        NEGATIVE_INFINITY => return Ok("-Infinity".to_owned()),
        POSITIVE | NEGATIVE => {}
        _ => return Err("invalid numeric sign".into()),
    }
    let digit_count = usize::try_from(digit_count).map_err(|_| "invalid numeric digit count")?;
    let digits = (0..digit_count)
        .map(|_| read_digit(&mut raw))
        .collect::<Result<Vec<i16>, DecodeError>>()?;
    if !raw.is_empty() {
        return Err("numeric value has trailing bytes".into());
    }

    let mut text = String::with_capacity(digits.len() * 4 + usize::from(scale) + 2);
    if sign == NEGATIVE {
        text.push('-');
    }
    push_integer_part(&mut text, &digits, weight);
    push_fraction(&mut text, &digits, weight, usize::from(scale));
    Ok(text)
}

fn read_digit(raw: &mut &[u8]) -> Result<i16, DecodeError> {
    let digit = i16::from_be_bytes(take(raw)?);
    if !(0..=MAX_DIGIT).contains(&digit) {
        return Err("invalid numeric digit".into());
    }
    Ok(digit)
}

/// The base-10000 digit at `index`, or zero when the value has no digit there (trailing zeros are not sent).
fn digit_at(digits: &[i16], index: i32) -> i16 {
    usize::try_from(index)
        .ok()
        .and_then(|index| digits.get(index))
        .copied()
        .unwrap_or(0)
}

fn push_integer_part(text: &mut String, digits: &[i16], weight: i16) {
    if weight < 0 {
        text.push('0');
        return;
    }
    text.push_str(&digit_at(digits, 0).to_string());
    for index in 1..=i32::from(weight) {
        text.push_str(&format!("{:04}", digit_at(digits, index)));
    }
}

fn push_fraction(text: &mut String, digits: &[i16], weight: i16, scale: usize) {
    if scale == 0 {
        return;
    }
    let mut fraction = String::with_capacity(scale + 4);
    let mut index = i32::from(weight) + 1;
    while fraction.len() < scale {
        fraction.push_str(&format!("{:04}", digit_at(digits, index)));
        index += 1;
    }
    fraction.truncate(scale);
    text.push('.');
    text.push_str(&fraction);
}

#[cfg(test)]
mod tests {
    use super::{NAN, NEGATIVE, NEGATIVE_INFINITY, POSITIVE, POSITIVE_INFINITY, format};

    fn numeric(weight: i16, sign: u16, scale: u16, digits: &[i16]) -> Vec<u8> {
        let count = i16::try_from(digits.len()).expect("test digits fit in i16");
        let mut raw = Vec::new();
        raw.extend_from_slice(&count.to_be_bytes());
        raw.extend_from_slice(&weight.to_be_bytes());
        raw.extend_from_slice(&sign.to_be_bytes());
        raw.extend_from_slice(&scale.to_be_bytes());
        for digit in digits {
            raw.extend_from_slice(&digit.to_be_bytes());
        }
        raw
    }

    #[test]
    fn formats_zero() {
        assert_eq!(format(&numeric(0, POSITIVE, 0, &[])).unwrap(), "0");
    }

    #[test]
    fn formats_a_value_with_integer_and_fraction() {
        assert_eq!(
            format(&numeric(0, POSITIVE, 2, &[123, 4500])).unwrap(),
            "123.45"
        );
    }

    #[test]
    fn keeps_trailing_zeros_of_the_scale() {
        assert_eq!(
            format(&numeric(0, NEGATIVE, 4, &[12, 3400])).unwrap(),
            "-12.3400"
        );
    }

    #[test]
    fn pads_inner_integer_groups() {
        assert_eq!(
            format(&numeric(2, POSITIVE, 0, &[1, 0, 5])).unwrap(),
            "100000005"
        );
    }

    #[test]
    fn fills_integer_groups_that_were_not_sent() {
        assert_eq!(format(&numeric(1, POSITIVE, 0, &[1])).unwrap(), "10000");
    }

    #[test]
    fn formats_small_fractions_with_leading_zero_groups() {
        assert_eq!(
            format(&numeric(-2, POSITIVE, 8, &[1])).unwrap(),
            "0.00000001"
        );
    }

    #[test]
    fn formats_a_fraction_below_one() {
        assert_eq!(format(&numeric(-1, POSITIVE, 3, &[10])).unwrap(), "0.001");
    }

    #[test]
    fn keeps_more_digits_than_a_float_can_hold() {
        let raw = numeric(4, POSITIVE, 4, &[1234, 5678, 9012, 3456, 7890, 1234]);

        assert_eq!(format(&raw).unwrap(), "12345678901234567890.1234");
    }

    #[test]
    fn formats_special_values() {
        assert_eq!(format(&numeric(0, NAN, 0, &[])).unwrap(), "NaN");
        assert_eq!(
            format(&numeric(0, POSITIVE_INFINITY, 0, &[])).unwrap(),
            "Infinity"
        );
        assert_eq!(
            format(&numeric(0, NEGATIVE_INFINITY, 0, &[])).unwrap(),
            "-Infinity"
        );
    }

    #[test]
    fn rejects_a_truncated_value() {
        let mut raw = numeric(0, POSITIVE, 0, &[1, 2]);
        raw.pop();

        assert!(format(&raw).is_err());
    }

    #[test]
    fn rejects_a_digit_out_of_range() {
        assert!(format(&numeric(0, POSITIVE, 0, &[10_000])).is_err());
    }
}
