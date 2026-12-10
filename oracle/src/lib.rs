//! Independent `BigUint` reference oracle for the wide-lane differential tests.
//!
//! Test-only. Never a dependency of `wide_b38`.
//!
//! The oracle decodes a balanced digit string into a signed mathematical value
//! backed by a `BigUint` magnitude. Decoding uses two Horner passes (positive
//! and negative contributions) followed by one comparison and one subtraction;
//! **no division is used**: the oracle must not share the operation under
//! test.
//!
//! The oracle never inspects or calls the native multiplication. Tests hand it
//! a digit slice, so every crossing is explicit.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use core::cmp::Ordering;

pub use num_bigint::{BigInt, BigUint, Sign};
use num_traits::{Euclid, One, Zero};

/// A signed mathematical value: `sign · mag`.
///
/// `sign` is `-1`, `0`, or `+1`; `mag` is zero exactly when `sign` is zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Oracle {
    /// `-1`, `0`, or `+1`.
    pub sign: i8,
    /// Absolute value.
    pub mag: BigUint,
}

impl Oracle {
    /// The additive identity.
    #[must_use]
    pub fn zero() -> Self {
        Self {
            sign: 0,
            mag: BigUint::zero(),
        }
    }

    /// A non-negative value from an unsigned magnitude.
    #[must_use]
    pub fn positive(mag: BigUint) -> Self {
        if mag.is_zero() {
            Self::zero()
        } else {
            Self { sign: 1, mag }
        }
    }

    /// `2^k` as an oracle value, built directly from `BigUint` shifts.
    #[must_use]
    pub fn pow2(k: usize) -> Self {
        Self::positive(BigUint::one() << k)
    }

    /// Decode a little-endian balanced digit string.
    ///
    /// `value = Σ dᵢ·38ⁱ`, computed as `P - M` where `P` sums the positive
    /// digits' place values and `M` the negative ones. This is a decoding,
    /// not an arithmetic shortcut: it uses only `BigUint` multiplication and
    /// addition.
    #[must_use]
    pub fn from_digits(digits: &[i8]) -> Self {
        let mut p = BigUint::zero();
        let mut m = BigUint::zero();
        for &d in digits.iter().rev() {
            p *= 38u32;
            m *= 38u32;
            if d > 0 {
                p += BigUint::from(d as u32);
            } else if d < 0 {
                m += BigUint::from(d.unsigned_abs() as u32);
            }
        }
        match p.cmp(&m) {
            Ordering::Greater => Self {
                sign: 1,
                mag: p - m,
            },
            Ordering::Less => Self {
                sign: -1,
                mag: m - p,
            },
            Ordering::Equal => Self::zero(),
        }
    }

    /// Decimal representation, with a leading `-` when negative.
    #[must_use]
    pub fn to_decimal(&self) -> String {
        match self.sign {
            0 => "0".to_string(),
            -1 => format!("-{}", self.mag),
            _ => self.mag.to_string(),
        }
    }

    /// Signed BigInt view, for independent arithmetic checks.
    #[must_use]
    pub fn to_bigint(&self) -> BigInt {
        let magnitude = BigInt::from(self.mag.clone());
        match self.sign {
            -1 => -magnitude,
            0 => BigInt::zero(),
            _ => magnitude,
        }
    }

    /// Build an oracle value from a signed BigInt.
    #[must_use]
    pub fn from_bigint(value: BigInt) -> Self {
        let sign = match value.sign() {
            Sign::Minus => -1,
            Sign::NoSign => 0,
            Sign::Plus => 1,
        };
        Self {
            sign,
            mag: value.magnitude().clone(),
        }
    }

    /// Independent Euclidean division using `BigInt`.
    ///
    /// Returns `None` for a zero divisor. This never calls the native lane.
    #[must_use]
    pub fn div_rem_euclidean(a: &Self, b: &Self) -> Option<(Self, Self)> {
        if b.sign == 0 {
            return None;
        }
        let (q, r) = a.to_bigint().div_rem_euclid(&b.to_bigint());
        Some((Self::from_bigint(q), Self::from_bigint(r)))
    }

    fn modulus_abs(modulus: &Self) -> Option<BigInt> {
        if modulus.sign == 0 {
            return None;
        }
        let value = modulus.to_bigint();
        Some(if value.sign() == Sign::Minus {
            -value
        } else {
            value
        })
    }

    /// `a mod |modulus|`, independently with BigInt.
    #[must_use]
    pub fn rem_euclidean(a: &Self, modulus: &Self) -> Option<Self> {
        let m = Self::modulus_abs(modulus)?;
        Some(Self::from_bigint(a.to_bigint().rem_euclid(&m)))
    }

    /// `(a + b) mod |modulus|`, independently with BigInt.
    #[must_use]
    pub fn add_mod(a: &Self, b: &Self, modulus: &Self) -> Option<Self> {
        let m = Self::modulus_abs(modulus)?;
        let sum = a.to_bigint() + b.to_bigint();
        Some(Self::from_bigint(sum.rem_euclid(&m)))
    }

    /// `(a - b) mod |modulus|`, independently with BigInt.
    #[must_use]
    pub fn sub_mod(a: &Self, b: &Self, modulus: &Self) -> Option<Self> {
        let m = Self::modulus_abs(modulus)?;
        let difference = a.to_bigint() - b.to_bigint();
        Some(Self::from_bigint(difference.rem_euclid(&m)))
    }

    /// `(a * b) mod |modulus|`, using a complete BigInt product.
    #[must_use]
    pub fn mul_mod(a: &Self, b: &Self, modulus: &Self) -> Option<Self> {
        let m = Self::modulus_abs(modulus)?;
        let product = a.to_bigint() * b.to_bigint();
        Some(Self::from_bigint(product.rem_euclid(&m)))
    }

    /// `base^exponent mod |modulus|`, independently with BigInt/BigUint.
    ///
    /// Returns `None` for a zero modulus or a negative exponent. `0^0` is
    /// `1 mod M`; modulus one returns zero. This never calls the native lane.
    #[must_use]
    pub fn pow_mod(base: &Self, exponent: &Self, modulus: &Self) -> Option<Self> {
        if exponent.sign < 0 {
            return None;
        }
        let m = Self::modulus_abs(modulus)?;
        if m == BigInt::one() {
            return Some(Self::zero());
        }
        if exponent.sign == 0 {
            return Some(Self::positive(BigUint::one()));
        }
        let base_mod = base.to_bigint().rem_euclid(&m);
        let base_u = base_mod.to_biguint()?;
        let modulus_u = m.to_biguint()?;
        let result = base_u.modpow(&exponent.mag, &modulus_u);
        Some(Self::positive(result))
    }

    /// Negation.
    #[must_use]
    pub fn neg(&self) -> Self {
        Self {
            sign: -self.sign,
            mag: self.mag.clone(),
        }
    }

    /// Exact sum.
    #[must_use]
    pub fn add(&self, other: &Self) -> Self {
        if self.sign == 0 {
            return other.clone();
        }
        if other.sign == 0 {
            return self.clone();
        }
        if self.sign == other.sign {
            return Self {
                sign: self.sign,
                mag: &self.mag + &other.mag,
            };
        }
        match self.mag.cmp(&other.mag) {
            Ordering::Greater => Self {
                sign: self.sign,
                mag: &self.mag - &other.mag,
            },
            Ordering::Less => Self {
                sign: other.sign,
                mag: &other.mag - &self.mag,
            },
            Ordering::Equal => Self::zero(),
        }
    }

    /// Exact difference.
    #[must_use]
    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.neg())
    }

    /// Exact product. This is `BigUint` multiplication — the independent
    /// reference, never the native lane.
    #[must_use]
    pub fn mul(&self, other: &Self) -> Self {
        if self.sign == 0 || other.sign == 0 {
            return Self::zero();
        }
        Self {
            sign: self.sign * other.sign,
            mag: &self.mag * &other.mag,
        }
    }

    /// Numeric comparison.
    #[must_use]
    pub fn cmp_value(&self, other: &Self) -> Ordering {
        match self.sign.cmp(&other.sign) {
            Ordering::Equal => match self.sign {
                0 => Ordering::Equal,
                1 => self.mag.cmp(&other.mag),
                _ => other.mag.cmp(&self.mag),
            },
            other_ordering => other_ordering,
        }
    }
}

/// The number of digits in the canonical balanced representation of a positive
/// value, derived independently from the digit-set bound.
///
/// The largest `n`-digit value is `19·(38ⁿ − 1)/37`, so `n` is the smallest
/// count with `38ⁿ ≥ (37v + 19)/19` rounded up. No native arithmetic and no
/// re-encoding is involved.
#[must_use]
pub fn minimal_positive_digit_count(v: &BigUint) -> usize {
    if v.is_zero() {
        return 0;
    }
    let target = (v * 37u32 + 37u32) / 19u32;
    let mut p = BigUint::from(38u32);
    let mut n = 1usize;
    while p < target {
        p *= 38u32;
        n += 1;
    }
    n
}

/// Bit-level trailing-zero count of a nonzero magnitude.
///
/// This is deliberately not the native repeated-halving loop: the oracle
/// inspects bytes, so a decomposition defect in one lane does not reproduce
/// automatically in the other.
fn trailing_zero_bits(value: &BigUint) -> u64 {
    let mut count = 0u64;
    for byte in value.to_bytes_le() {
        if byte == 0 {
            count += 8;
        } else {
            count += u64::from(byte.trailing_zeros());
            break;
        }
    }
    count
}

/// How a single witness run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WitnessKind {
    /// `a^d ≡ 1 (mod n)` immediately.
    InitialOne,
    /// `a^d ≡ -1 (mod n)` immediately.
    InitialMinusOne,
    /// The squaring at the given index reached `n - 1`.
    HitMinusOne(u32),
    /// The squaring at the given index reached `1` before `n - 1`.
    HitOne(u32),
    /// The chain was exhausted without reaching `n - 1`.
    Exhausted,
}

impl WitnessKind {
    /// `true` when the witness accepts the candidate.
    #[must_use]
    pub fn passes(&self) -> bool {
        matches!(
            self,
            Self::InitialOne | Self::InitialMinusOne | Self::HitMinusOne(_)
        )
    }
}

/// Independent record of one witness evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WitnessTrace {
    /// The base that was used.
    pub base: u32,
    /// The `s` of `n - 1 = d · 2^s`.
    pub s: u32,
    /// Squarings performed.
    pub squarings: u32,
    /// How the run ended.
    pub kind: WitnessKind,
}

impl WitnessTrace {
    /// `true` when the witness accepts the candidate.
    #[must_use]
    pub fn passes(&self) -> bool {
        self.kind.passes()
    }
}

impl Oracle {
    /// Independent `n - 1 = d · 2^s` for odd `n > 2`.
    ///
    /// Returns `None` for even values and for values below three. The power of
    /// two is counted from bytes, not by repeated division.
    #[must_use]
    pub fn decompose(n: &Self) -> Option<(BigUint, BigUint, u32)> {
        let value = n.to_bigint();
        if value <= BigInt::from(2) {
            return None;
        }
        let magnitude = value.magnitude();
        if !magnitude.bit(0) {
            return None;
        }
        let n_minus_one = magnitude.clone() - BigUint::one();
        let s = trailing_zero_bits(&n_minus_one);
        if s == 0 {
            return None;
        }
        let d = n_minus_one.clone() >> (s as usize);
        Some((n_minus_one, d, s as u32))
    }

    /// Independent strong-witness trace for one base.
    ///
    /// Returns `None` when the candidate is even or below three. Uses
    /// `BigUint::modpow`; it never calls the native lane.
    #[must_use]
    pub fn witness_trace(n: &Self, base: u32) -> Option<WitnessTrace> {
        let (n_minus_one, d, s) = Self::decompose(n)?;
        let value = n.to_bigint();
        let modulus = value.magnitude();
        let witness = BigUint::from(base) % modulus;
        let mut x = witness.modpow(&d, modulus);
        if x == BigUint::one() {
            return Some(WitnessTrace {
                base,
                s,
                squarings: 0,
                kind: WitnessKind::InitialOne,
            });
        }
        if x == n_minus_one {
            return Some(WitnessTrace {
                base,
                s,
                squarings: 0,
                kind: WitnessKind::InitialMinusOne,
            });
        }
        for j in 1..s {
            x = (&x * &x) % modulus;
            if x == n_minus_one {
                return Some(WitnessTrace {
                    base,
                    s,
                    squarings: j,
                    kind: WitnessKind::HitMinusOne(j),
                });
            }
            if x == BigUint::one() {
                return Some(WitnessTrace {
                    base,
                    s,
                    squarings: j,
                    kind: WitnessKind::HitOne(j),
                });
            }
        }
        Some(WitnessTrace {
            base,
            s,
            squarings: s - 1,
            kind: WitnessKind::Exhausted,
        })
    }

    /// Independent twelve-witness run over the given bases.
    ///
    /// Stops at the first failing witness, exactly as a classifier would, but
    /// computes every step with `BigUint`. Returns `None` for even candidates
    /// and for values below three.
    #[must_use]
    pub fn miller_rabin(n: &Self, witnesses: &[u32]) -> Option<MrReport> {
        let (_, _, s) = Self::decompose(n)?;
        let mut traces = Vec::new();
        for &base in witnesses {
            let trace = Self::witness_trace(n, base)?;
            let failed = !trace.passes();
            traces.push(trace);
            if failed {
                break;
            }
        }
        Some(MrReport { s, traces })
    }

    /// Exact primality by trial division. Intended for small values only; the
    /// cost is `O(sqrt(n))` and it is not used on wide candidates.
    #[must_use]
    pub fn is_prime_by_trial_division(n: &Self) -> bool {
        let value = n.to_bigint();
        if value < BigInt::from(2) {
            return false;
        }
        let two = BigInt::from(2);
        if (&value % &two).is_zero() {
            return value == two;
        }
        let mut divisor = BigInt::from(3);
        while (&divisor * &divisor) <= value {
            if (&value % &divisor).is_zero() {
                return false;
            }
            divisor += 2;
        }
        true
    }
}

/// Independent Miller–Rabin run: the decomposition and the witness traces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MrReport {
    /// The `s` of `n - 1 = d · 2^s`.
    pub s: u32,
    /// Traces in evaluation order, stopping at the first failure.
    pub traces: Vec<WitnessTrace>,
}

impl MrReport {
    /// The first failing witness, if the candidate is composite for this set.
    #[must_use]
    pub fn first_failure(&self) -> Option<&WitnessTrace> {
        self.traces.iter().find(|trace| !trace.passes())
    }

    /// `true` when every requested witness passed.
    #[must_use]
    pub fn all_pass(&self) -> bool {
        self.first_failure().is_none()
    }
}
