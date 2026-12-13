//! Native arbitrary-width balanced base-38 integers.
//!
//! Independent research implementation of the BALANCED38 wide lane. This
//! crate has **zero** normal dependencies: it never links `balanced38`,
//! `libb38`, `num-bigint`, or any other arithmetic lane.
//!
//! # Number system
//!
//! Radix 38, digits in `[-18, +19]`, little-endian. The digit set
//! `{-18..-1, 0, +1..+19}` is a complete residue system mod 38, so every
//! integer has exactly one canonical digit string once trailing zeros are
//! removed. Zero is the empty vector. Interior zero digits are legal; a
//! trailing zero digit is not.
//!
//! This is the established representation of `balanced38` 1.2.1. It is
//! reproduced here, not modified: the asymmetric range `[-18, 19]` is
//! load-bearing and must not be "corrected" to `[-19, 18]` or `[-19, 19]`.
//!
//! # i128 policy
//!
//! No arithmetic is performed through `i128`. [`WideBalanced38::from_i128`]
//! and [`WideBalanced38::checked_to_i128`] are boundary conversions only.
//! The outgoing door returns `None` rather than wrapping.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use core::cmp::Ordering;
use core::fmt;
use core::str::FromStr;

mod add;
mod cmp;
mod div;
mod modarith;
mod mul;
mod primality;

pub use primality::{
    Classification, CompositeEvidence, InconclusiveReason, InconclusiveReport,
    IneligibleReason, Primality, PrimeEvidence, ProbableEvidence, WitnessSetId,
};

/// Radix of the lane.
pub const RADIX: i64 = 38;

/// Smallest permitted digit.
pub const DIGIT_MIN: i8 = -18;

/// Largest permitted digit.
pub const DIGIT_MAX: i8 = 19;

/// Largest operand length, in digits, for which every multiplication
/// intermediate is derived to fit in `i64`.
///
/// This is a documented safety derivation, not a Lean theorem and not a
/// machine-checked proof. The formula is checked arithmetically in `mul.rs`
/// and by a unit test on the bound itself.
///
/// Derivation (see `mul.rs`): with `n = min(len(a), len(b))`, a raw column
/// holds at most `361·n`, the carry satisfies `|carry| ≤ (361·n + 19)/37`, and
/// therefore `|t| ≤ (38·361·n + 19)/37 ≤ 370.757·n + 0.51`. Solving
/// `370.757·n + 0.51 ≤ i64::MAX` gives the constant below.
///
/// Reaching this limit would require roughly 0.345 EiB of column buffer, so in
/// practice the binding boundary is the policy in
/// [`MAX_MULTIPLICAND_DIGITS`], not `i64`. This check remains as the outer
/// correctness guard so that no input can overflow silently.
///
/// The carry step is evaluated as `t.div_euclid(38) + (r > 19)` rather than
/// `(t - d)/38`, so the fold intermediate never exceeds `|t|`. At this limit
/// `column_bound(N) = i64::MAX - 18`.
pub const MAX_SAFE_OPERAND_DIGITS: u64 = 24_877_151_579_211_744;

/// Practical operand-width policy for multiplication.
///
/// This is a resource-safety boundary, not a mathematical limit of the
/// representation. With both operands at this length the column buffer is
/// `2 * 4096 * 8 = 64 KiB`, so a multiplication cannot request an
/// unreasonable allocation on the research machine.
///
/// It may be changed deliberately in a future stage by editing this constant.
/// Raising it does not alter the arithmetic; lowering it refuses wider
/// operands with [`ArithmeticError::OperandTooLong`]. Time remains `O(la·lb)`
/// and memory `O(la + lb)`; this limit does not make wide multiplication cheap.
pub const MAX_MULTIPLICAND_DIGITS: usize = 4096;

/// Project-wide practical operand-width policy.
///
/// This is an alias for [`MAX_MULTIPLICAND_DIGITS`]; the value is unchanged.
/// Division reuses the same boundary.
pub const MAX_OPERAND_DIGITS: usize = MAX_MULTIPLICAND_DIGITS;

/// Failure reported by a [`WideBalanced38`] operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ArithmeticError {
    /// A digit lay outside `[-18, 19]`.
    DigitOutOfRange {
        /// Little-endian position of the offending digit.
        index: usize,
        /// The offending value.
        digit: i8,
    },
    /// An operand exceeded the derived accumulator bound.
    OperandTooWide {
        /// `min(len(a), len(b))` for the requested operation.
        min_digits: usize,
        /// The documented limit, [`MAX_SAFE_OPERAND_DIGITS`].
        limit: u64,
    },
    /// An operand exceeded the configured practical operand width.
    OperandTooLong {
        /// Length of the longer operand, in digits.
        digits: usize,
        /// The configured policy limit, [`MAX_OPERAND_DIGITS`].
        limit: usize,
    },
    /// The divisor of a division was zero.
    DivisionByZero,
    /// The exponent of a modular power was negative.
    NegativeExponent,
    /// A vector allocation failed.
    AllocationFailed,
}

impl fmt::Display for ArithmeticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DigitOutOfRange { index, digit } => {
                write!(f, "digit {digit} at place {index} is outside [-18, 19]")
            }
            Self::OperandTooWide { min_digits, limit } => write!(
                f,
                "operand width {min_digits} exceeds the derived accumulator limit {limit}"
            ),
            Self::OperandTooLong { digits, limit } => write!(
                f,
                "operand length {digits} exceeds the practical operand limit {limit}"
            ),
            Self::DivisionByZero => f.write_str("division by zero"),
            Self::NegativeExponent => f.write_str("negative exponent"),
            Self::AllocationFailed => f.write_str("allocation failed"),
        }
    }
}

impl std::error::Error for ArithmeticError {}

/// Failure reported when parsing the textual digit-vector form.
///
/// The accepted form is the one produced by [`WideBalanced38`]'s `Display`:
/// a bracketed, comma-separated, little-endian list such as `[1, -18, 19]`.
/// `[]` is the Void (zero). Trailing zero digits are trimmed, matching
/// [`WideBalanced38::try_from_digits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParseError {
    /// The input was empty after trimming whitespace.
    Empty,
    /// The input did not begin with `[`.
    MissingOpenBracket,
    /// The input did not end with `]`.
    MissingCloseBracket,
    /// A digit slot was empty, for example `[1,,2]` or `[1,]`.
    EmptyDigit {
        /// Zero-based position of the empty slot.
        index: usize,
    },
    /// A digit slot was not a decimal integer.
    InvalidDigit {
        /// Zero-based position of the invalid slot.
        index: usize,
    },
    /// A parsed digit was outside the permitted `[-18, 19]`.
    DigitOutOfRange {
        /// Zero-based position of the offending digit.
        index: usize,
        /// The offending value.
        digit: i32,
    },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("empty input; expected \"[]\" or \"[d0, d1, ...]\""),
            Self::MissingOpenBracket => f.write_str("missing '['"),
            Self::MissingCloseBracket => f.write_str("missing ']'"),
            Self::EmptyDigit { index } => {
                write!(f, "empty digit at place {index}")
            }
            Self::InvalidDigit { index } => {
                write!(f, "invalid digit at place {index}")
            }
            Self::DigitOutOfRange { index, digit } => {
                write!(f, "digit {digit} at place {index} is outside [-18, 19]")
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// Failure reported when parsing the compact `libb38`-style string.
///
/// The accepted form is a sign (`+` or `-`), then base-38 digits most
/// significant first: `0-9` → 0–9, `a-z` → 10–35, `_` → 36, `~` → 37.
/// `"0"` is the Void. Non-zero values require an explicit sign and have no
/// leading zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Base38ParseError {
    /// The input was empty.
    Empty,
    /// A non-zero input did not begin with `+` or `-`.
    MissingSign,
    /// The sign was present but no digit followed it.
    EmptyDigits,
    /// The digit list began with `0` (zero is the bare `"0"`).
    LeadingZero,
    /// A character was not in the compact base-38 alphabet.
    InvalidCharacter {
        /// Zero-based position after the sign.
        index: usize,
        /// The offending character.
        ch: char,
    },
    /// An internal conversion or allocation failed.
    Internal,
}

impl fmt::Display for Base38ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("empty compact base-38 string"),
            Self::MissingSign => f.write_str("missing '+' or '-' sign"),
            Self::EmptyDigits => f.write_str("no digits after the sign"),
            Self::LeadingZero => f.write_str("leading zero digit"),
            Self::InvalidCharacter { index, ch } => {
                write!(f, "invalid compact base-38 character {ch:?} at place {index}")
            }
            Self::Internal => f.write_str("internal compact base-38 conversion failure"),
        }
    }
}

impl std::error::Error for Base38ParseError {}

/// An arbitrary-width balanced base-38 integer.
///
/// Invariants, enforced by every constructor and every operation:
///
/// 1. every digit lies in `[-18, 19]`;
/// 2. the digit vector is little-endian;
/// 3. it is empty (zero) or its last digit is non-zero.
///
/// Together these make the representation canonical: equal values have equal
/// digit vectors, so `Eq`, `Hash` and `Ord` agree.
#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct WideBalanced38 {
    digits: Vec<i8>,
}

impl fmt::Debug for WideBalanced38 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WideBalanced38")
            .field("len", &self.digits.len())
            .field("top", &self.digits.last().copied().unwrap_or(0))
            .finish()
    }
}

impl WideBalanced38 {
    /// The additive identity — the empty digit vector.
    #[must_use]
    pub fn zero() -> Self {
        Self { digits: Vec::new() }
    }

    /// Validate and canonicalise a little-endian digit vector.
    ///
    /// Trailing zeros are removed; interior zeros are preserved. No digit
    /// outside `[-18, 19]` may enter a value through this door.
    ///
    /// # Errors
    ///
    /// Returns [`ArithmeticError::DigitOutOfRange`] if any digit is outside
    /// `[-18, 19]`.
    pub fn try_from_digits(digits: Vec<i8>) -> Result<Self, ArithmeticError> {
        Self::try_from_canonical(digits)
    }

    /// Internal fallible constructor: validate every digit in **all** build
    /// profiles, trim trailing zeros, and preserve interior zeros.
    ///
    /// This is the crate-internal door for operation outputs. It is
    /// `pub(crate)` so no external caller can bypass validation, and it is
    /// deliberately fallible rather than an unchecked shortcut: an internal
    /// range defect surfaces as [`ArithmeticError::DigitOutOfRange`] in both
    /// debug and release builds.
    pub(crate) fn try_from_canonical(
        mut digits: Vec<i8>,
    ) -> Result<Self, ArithmeticError> {
        for (index, &digit) in digits.iter().enumerate() {
            if !(DIGIT_MIN..=DIGIT_MAX).contains(&digit) {
                return Err(ArithmeticError::DigitOutOfRange { index, digit });
            }
        }
        while digits.last() == Some(&0) {
            digits.pop();
        }
        Ok(Self { digits })
    }

    /// Crate-internal fallible constructor for a small non-negative value.
    ///
    /// Builds canonical balanced digits with a fallible reservation. The
    /// primality lane uses it for its short constant operands (witnesses,
    /// small primes, the bound 1369). The one fixed ψ₁₂ i128 constant is
    /// constructed once with the infallible `from_i128`; it is a compile-time
    /// literal, not caller data. `38^7 > u32::MAX`, so seven digits suffice.
    pub(crate) fn try_small(value: u32) -> Result<Self, ArithmeticError> {
        let mut digits: Vec<i8> = Vec::new();
        digits
            .try_reserve_exact(7)
            .map_err(|_| ArithmeticError::AllocationFailed)?;
        let mut rest = value;
        while rest != 0 {
            let r = rest % 38;
            if r > 19 {
                digits.push((r as i32 - 38) as i8);
                rest = rest / 38 + 1;
            } else {
                digits.push(r as i8);
                rest /= 38;
            }
        }
        Self::try_from_canonical(digits)
    }

    /// The digits, little-endian.
    #[must_use]
    pub fn as_digits(&self) -> &[i8] {
        &self.digits
    }

    /// Number of digits (zero has length 0).
    #[must_use]
    pub fn len(&self) -> usize {
        self.digits.len()
    }

    /// True when the value is zero.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.digits.is_empty()
    }

    /// True when the value is zero.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    /// `-1`, `0`, or `+1`.
    #[must_use]
    pub fn signum(&self) -> i8 {
        match self.digits.last() {
            None => 0,
            Some(&d) if d > 0 => 1,
            Some(_) => -1,
        }
    }

    /// True when strictly negative.
    #[must_use]
    pub fn is_negative(&self) -> bool {
        self.signum() < 0
    }

    /// True when strictly positive.
    #[must_use]
    pub fn is_positive(&self) -> bool {
        self.signum() > 0
    }

    /// Build a value from a conventional integer. Boundary operation only —
    /// the residue walk is exact and never wraps.
    #[must_use]
    pub fn from_i128(v: i128) -> Self {
        if v == 0 {
            return Self::zero();
        }
        let mut digits: Vec<i8> = Vec::with_capacity(25);
        let mut n = v;
        let radix = i128::from(RADIX);
        while n != 0 {
            let r = n.rem_euclid(radix); // 0..=37
            let d = if r > 19 { r - 38 } else { r }; // -18..=19
            digits.push(d as i8);
            // n = d + 38·q, so q = n.div_euclid(38) + (r > 19).
            // div_euclid is total here (divisor 38), including at i128::MIN.
            n = n.div_euclid(radix) + i128::from(r > 19);
        }
        Self { digits }
    }

    /// Fold to `i128`, refusing values outside `[i128::MIN, i128::MAX]`.
    ///
    /// This is the honest boundary door: it returns `None` instead of
    /// wrapping. There is deliberately no wrapping variant.
    #[must_use]
    pub fn checked_to_i128(&self) -> Option<i128> {
        let mut acc: i128 = 0;
        for &d in self.digits.iter().rev() {
            acc = acc
                .checked_mul(i128::from(RADIX))?
                .checked_add(i128::from(d))?;
        }
        Some(acc)
    }

    /// Absolute value.
    ///
    /// # Errors
    ///
    /// Returns [`ArithmeticError::AllocationFailed`] if the copy cannot be
    /// allocated.
    pub fn try_abs(&self) -> Result<Self, ArithmeticError> {
        if self.is_negative() {
            return self.try_neg();
        }
        let mut digits: Vec<i8> = Vec::new();
        digits
            .try_reserve_exact(self.digits.len())
            .map_err(|_| ArithmeticError::AllocationFailed)?;
        digits.extend_from_slice(&self.digits);
        Self::try_from_canonical(digits)
    }
}

/// Signed ordering. Allocation-free; see [`WideBalanced38::cmp_signed`].
impl Ord for WideBalanced38 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_signed(other)
    }
}

impl PartialOrd for WideBalanced38 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The little-endian digit-vector form: `[]`, `[1]`, `[0, 1]`, `[-18, 1]`.
///
/// This is the unambiguous value form. It is the same bracket style as the
/// family `balanced38` model, not the compact `libb38` string.
impl fmt::Display for WideBalanced38 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[")?;
        for (index, digit) in self.digits.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{digit}")?;
        }
        f.write_str("]")
    }
}

/// Parse the little-endian digit-vector form produced by `Display`.
///
/// Whitespace around the brackets and around each digit is ignored. A bare
/// `[]` parses to zero; `[0]` also parses to zero after trailing-zero
/// trimming. Digits outside `[-18, 19]` are refused.
impl FromStr for WideBalanced38 {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let input = s.trim();
        if input.is_empty() {
            return Err(ParseError::Empty);
        }
        if !input.starts_with('[') {
            return Err(ParseError::MissingOpenBracket);
        }
        if !input.ends_with(']') {
            return Err(ParseError::MissingCloseBracket);
        }
        let inner = &input[1..input.len() - 1];
        if inner.trim().is_empty() {
            return Ok(Self::zero());
        }
        let mut digits: Vec<i8> = Vec::new();
        for (index, slot) in inner.split(',').enumerate() {
            let slot = slot.trim();
            if slot.is_empty() {
                return Err(ParseError::EmptyDigit { index });
            }
            let value: i32 = slot
                .parse()
                .map_err(|_| ParseError::InvalidDigit { index })?;
            if !(i32::from(DIGIT_MIN)..=i32::from(DIGIT_MAX)).contains(&value) {
                return Err(ParseError::DigitOutOfRange { index, digit: value });
            }
            digits.push(value as i8);
        }
        while digits.last() == Some(&0) {
            digits.pop();
        }
        Ok(Self { digits })
    }
}

impl WideBalanced38 {
    /// The compact `libb38`-style string: `+`/`-`, base-38 digits
    /// `0-9`/`a-z`/`_`/`~`, most significant first, no leading zeros.
    /// Zero is the bare `"0"`.
    ///
    /// # Errors
    ///
    /// Returns [`ArithmeticError`] if the absolute value or the output
    /// buffer cannot be allocated.
    pub fn to_base38_string(&self) -> Result<String, ArithmeticError> {
        if self.is_zero() {
            return Ok("0".to_string());
        }
        let sign = if self.is_negative() { '-' } else { '+' };
        let dense = if self.is_negative() {
            let magnitude = self.try_abs()?;
            div::try_dense_digits(&magnitude)?
        } else {
            div::try_dense_digits(self)?
        };
        let mut out = String::new();
        out.try_reserve(dense.len() + 1)
            .map_err(|_| ArithmeticError::AllocationFailed)?;
        out.push(sign);
        for &digit in dense.iter().rev() {
            out.push(encode_base38_digit(digit));
        }
        Ok(out)
    }

    /// Parse the compact `libb38`-style string.
    ///
    /// `"0"` is the Void. A non-zero value requires an explicit `+` or `-`,
    /// at least one digit, and no leading zero. The alphabet is
    /// `0-9` → 0–9, `a-z` → 10–35, `_` → 36, `~` → 37, most significant
    /// digit first.
    ///
    /// # Errors
    ///
    /// Returns [`Base38ParseError`] for malformed input or an internal
    /// allocation failure.
    pub fn try_from_base38_str(s: &str) -> Result<Self, Base38ParseError> {
        if s.is_empty() {
            return Err(Base38ParseError::Empty);
        }
        if s == "0" {
            return Ok(Self::zero());
        }
        let mut chars = s.chars();
        let sign = chars.next().ok_or(Base38ParseError::Empty)?;
        let negative = match sign {
            '+' => false,
            '-' => true,
            _ => return Err(Base38ParseError::MissingSign),
        };
        let rest = chars.as_str();
        if rest.is_empty() {
            return Err(Base38ParseError::EmptyDigits);
        }
        if rest.starts_with('0') {
            return Err(Base38ParseError::LeadingZero);
        }
        let mut dense: Vec<u8> = Vec::new();
        dense
            .try_reserve(rest.len())
            .map_err(|_| Base38ParseError::Internal)?;
        for (index, ch) in rest.chars().enumerate() {
            let digit =
                decode_base38_char(ch).ok_or(Base38ParseError::InvalidCharacter { index, ch })?;
            dense.push(digit);
        }
        dense.reverse();
        let value = div::try_from_dense_digits(dense).map_err(|_| Base38ParseError::Internal)?;
        if negative {
            value.try_neg().map_err(|_| Base38ParseError::Internal)
        } else {
            Ok(value)
        }
    }
}

fn encode_base38_digit(digit: u8) -> char {
    match digit {
        0..=9 => char::from(b'0' + digit),
        10..=35 => char::from(b'a' + (digit - 10)),
        36 => '_',
        37 => '~',
        _ => unreachable!("dense digit outside 0..=37"),
    }
}

fn decode_base38_char(ch: char) -> Option<u8> {
    match ch {
        '0'..='9' => Some(ch as u8 - b'0'),
        'a'..='z' => Some(ch as u8 - b'a' + 10),
        '_' => Some(36),
        '~' => Some(37),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_constructor_rejects_out_of_range_digits() {
        for d in [-19i8, 20, i8::MIN, i8::MAX] {
            match WideBalanced38::try_from_canonical(vec![d]) {
                Err(ArithmeticError::DigitOutOfRange { digit, .. }) => {
                    assert_eq!(digit, d);
                }
                other => panic!("expected DigitOutOfRange for {d}, got {other:?}"),
            }
        }
    }

    #[test]
    fn internal_constructor_preserves_canonical_rules() {
        assert_eq!(
            WideBalanced38::try_from_canonical(vec![5, 0, 0])
                .unwrap()
                .as_digits(),
            &[5i8]
        );
        assert_eq!(
            WideBalanced38::try_from_canonical(vec![0, 0, 1])
                .unwrap()
                .as_digits(),
            &[0i8, 0, 1]
        );
        assert!(WideBalanced38::try_from_canonical(vec![0])
            .unwrap()
            .is_zero());
    }
}
