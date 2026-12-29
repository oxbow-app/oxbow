//! Numeric cells ordered by value, across integers, floats and exact decimals.

use std::cmp::Ordering;

/// A number taken from an `Int`, `Float` or `Decimal` cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Number<'a> {
    Int(i64),
    Float(f64),
    Decimal(Decimal<'a>),
}

/// An exact decimal, read from its canonical text without rounding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Decimal<'a> {
    /// `int` has no leading zeros and `frac` no trailing ones, so zero is two empty strings (never negative).
    Finite {
        negative: bool,
        int: &'a str,
        frac: &'a str,
    },
    Infinite {
        negative: bool,
    },
    NaN,
}

/// Where a number sits on the line: `-Infinity` < finite numbers < `Infinity` < `NaN`, as PostgreSQL orders
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Band {
    NegativeInfinity,
    Finite,
    Infinity,
    NaN,
}

impl<'a> Number<'a> {
    /// The decimal behind `text`. Text that is not a plain decimal (an exponent, say) is read as a float, and
    /// text that is no number at all sorts with `NaN`.
    pub(super) fn decimal(text: &'a str) -> Self {
        if let Some(decimal) = Decimal::parse(text) {
            return Number::Decimal(decimal);
        }
        text.trim()
            .parse::<f64>()
            .map_or(Number::Decimal(Decimal::NaN), Number::Float)
    }

    pub(super) fn compare(&self, other: &Self) -> Ordering {
        self.band().cmp(&other.band()).then_with(|| {
            if self.band() != Band::Finite {
                return Ordering::Equal;
            }
            self.compare_finite(other)
        })
    }

    fn band(&self) -> Band {
        match self {
            Number::Int(_) => Band::Finite,
            Number::Float(value) if value.is_nan() => Band::NaN,
            Number::Float(value) if value.is_infinite() => infinity_band(*value < 0.0),
            Number::Float(_) => Band::Finite,
            Number::Decimal(Decimal::Finite { .. }) => Band::Finite,
            Number::Decimal(Decimal::Infinite { negative }) => infinity_band(*negative),
            Number::Decimal(Decimal::NaN) => Band::NaN,
        }
    }

    /// Both numbers are finite. Integers and decimals compare exactly; a float compares as a float.
    fn compare_finite(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Number::Int(a), Number::Int(b)) => a.cmp(b),
            (Number::Decimal(a), Number::Decimal(b)) => a.compare_finite(b),
            (Number::Int(a), Number::Decimal(b)) => compare_int_with_decimal(*a, b),
            (Number::Decimal(a), Number::Int(b)) => compare_int_with_decimal(*b, a).reverse(),
            _ => self
                .approximate()
                .partial_cmp(&other.approximate())
                .unwrap_or(Ordering::Equal),
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a float compared with an integer is compared as a float"
    )]
    fn approximate(&self) -> f64 {
        match self {
            Number::Int(value) => *value as f64,
            Number::Float(value) => *value,
            Number::Decimal(decimal) => decimal.approximate(),
        }
    }
}

fn infinity_band(negative: bool) -> Band {
    if negative {
        Band::NegativeInfinity
    } else {
        Band::Infinity
    }
}

/// Compares an integer with a finite decimal exactly, through the integer's own digits.
fn compare_int_with_decimal(int: i64, decimal: &Decimal<'_>) -> Ordering {
    let digits = int.unsigned_abs().to_string();
    let as_decimal = Decimal::Finite {
        negative: int < 0,
        int: digits.trim_start_matches('0'),
        frac: "",
    };
    as_decimal.compare_finite(decimal)
}

impl<'a> Decimal<'a> {
    /// Reads `[+-]digits[.digits]`, `NaN` and `[+-]Infinity`; `None` for anything else.
    fn parse(text: &'a str) -> Option<Self> {
        let text = text.trim();
        let (negative, unsigned) = match text.as_bytes().first() {
            Some(b'-') => (true, &text[1..]),
            Some(b'+') => (false, &text[1..]),
            _ => (false, text),
        };
        if unsigned.eq_ignore_ascii_case("nan") {
            return Some(Decimal::NaN);
        }
        if unsigned.eq_ignore_ascii_case("infinity") || unsigned.eq_ignore_ascii_case("inf") {
            return Some(Decimal::Infinite { negative });
        }
        let (int, frac) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let digits_only = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if int.is_empty() && frac.is_empty() || !digits_only(int) || !digits_only(frac) {
            return None;
        }
        let int = int.trim_start_matches('0');
        let frac = frac.trim_end_matches('0');
        let zero = int.is_empty() && frac.is_empty();
        Some(Decimal::Finite {
            negative: negative && !zero,
            int,
            frac,
        })
    }

    /// Both decimals are finite: the sign first, then the magnitude digit by digit.
    fn compare_finite(&self, other: &Self) -> Ordering {
        let (
            Decimal::Finite {
                negative: a_negative,
                int: a_int,
                frac: a_frac,
            },
            Decimal::Finite {
                negative: b_negative,
                int: b_int,
                frac: b_frac,
            },
        ) = (self, other)
        else {
            return Ordering::Equal;
        };
        if a_negative != b_negative {
            return if *a_negative {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        // Without leading zeros a longer integer part is the bigger one; without trailing zeros the
        // fractional digits compare as text.
        let magnitude = a_int
            .len()
            .cmp(&b_int.len())
            .then_with(|| a_int.cmp(b_int))
            .then_with(|| a_frac.cmp(b_frac));
        if *a_negative {
            magnitude.reverse()
        } else {
            magnitude
        }
    }

    fn approximate(&self) -> f64 {
        match self {
            Decimal::Finite {
                negative,
                int,
                frac,
            } => {
                let sign = if *negative { "-" } else { "" };
                format!("{sign}0{int}.{frac}0").parse().unwrap_or(f64::NAN)
            }
            Decimal::Infinite { negative: true } => f64::NEG_INFINITY,
            Decimal::Infinite { negative: false } => f64::INFINITY,
            Decimal::NaN => f64::NAN,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(text: &str) -> Number<'_> {
        Number::decimal(text)
    }

    #[test]
    fn decimals_compare_exactly_beyond_float_precision() {
        assert_eq!(
            decimal("12345678901234567890.000000000000000001")
                .compare(&decimal("12345678901234567890.000000000000000002")),
            Ordering::Less
        );
    }

    #[test]
    fn decimals_ignore_leading_and_trailing_zeros_and_the_sign_of_zero() {
        assert_eq!(decimal("007.50").compare(&decimal("7.5")), Ordering::Equal);
        assert_eq!(decimal("-0.00").compare(&decimal("0")), Ordering::Equal);
    }

    #[test]
    fn negative_decimals_order_by_reversed_magnitude() {
        assert_eq!(decimal("-10.5").compare(&decimal("-2")), Ordering::Less);
        assert_eq!(
            decimal("-0.45").compare(&decimal("-0.5")),
            Ordering::Greater
        );
    }

    #[test]
    fn integers_and_decimals_compare_exactly() {
        assert_eq!(
            Number::Int(i64::MAX).compare(&decimal("9223372036854775807.1")),
            Ordering::Less
        );
        assert_eq!(decimal("-3").compare(&Number::Int(-3)), Ordering::Equal);
        assert_eq!(Number::Int(0).compare(&decimal("0.000")), Ordering::Equal);
    }

    #[test]
    fn floats_compare_with_integers_and_decimals_as_floats() {
        assert_eq!(Number::Float(2.5).compare(&Number::Int(3)), Ordering::Less);
        assert_eq!(
            Number::Float(2.5).compare(&decimal("2.25")),
            Ordering::Greater
        );
    }

    #[test]
    fn infinities_bound_the_finite_numbers_and_nan_comes_last() {
        let ordered = [
            Number::Float(f64::NEG_INFINITY),
            decimal("-1e300"),
            Number::Int(0),
            decimal("Infinity"),
            Number::Float(f64::NAN),
        ];
        for pair in ordered.windows(2) {
            assert_ne!(pair[0].compare(&pair[1]), Ordering::Greater, "{pair:?}");
        }
        assert_eq!(
            decimal("NaN").compare(&Number::Float(f64::NAN)),
            Ordering::Equal
        );
    }

    #[test]
    fn text_that_is_no_number_sorts_with_nan() {
        assert_eq!(decimal("abc").compare(&decimal("NaN")), Ordering::Equal);
    }
}
