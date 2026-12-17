//! Native arbitrary-width Euclidean division.
//!
//! # Contract
//!
//! `try_div_rem_euclidean(a, b)` returns `(q, r)` with
//!
//! ```text
//! a = b*q + r,   0 <= r < |b|,   b != 0
//! ```
//!
//! and canonical `q`, `r`. This is Euclidean, not truncating, division.
//!
//! # Algorithm
//!
//! Magnitude restoring long division on private dense base-38 digits
//! (`0..=37`), followed by balanced re-encoding and a signed fixup:
//!
//! 1. split signs and take native absolute values;
//! 2. convert both magnitudes to dense digits;
//! 3. process dividend digits from most significant to least significant;
//! 4. maintain `0 <= r < B` before each digit;
//! 5. bring down `r' = 38*r + d` (a base-38 shift plus a digit, so
//!    `0 <= r' < 38*B`);
//! 6. binary-search the unique `q_digit in 0..=37` with
//!    `q_digit*B <= r' < (q_digit+1)*B`;
//! 7. subtract and continue;
//! 8. re-encode dense quotient/remainder and apply the sign fixup.
//!
//! The remainder invariant is preserved by construction: before a step
//! `r < B`, after bringing down `r' < 38*B`, so the search range is complete;
//! after subtracting the selected product, `r < B` again.
//!
//! # Overflow
//!
//! Only per-digit temporaries are used:
//!
//! * `r' = 38*r + d <= 38*37 + 37 = 1443`;
//! * `q_digit*B_digit + carry <= 37*37 + 36 = 1405`;
//! * dense subtraction stays in `0..=37`;
//! * balanced->dense `t = d + borrow` lies in `[-19, 19]`;
//! * dense->balanced `t = m + carry` lies in `[0, 38]`.
//!
//! All fit `i16`/`u16` with a large margin; the implementation uses those
//! smaller types, not `i32` or `i64`. No machine integer holds the value.

use core::cmp::Ordering;

use crate::{ArithmeticError, WideBalanced38, MAX_OPERAND_DIGITS};

#[cfg(test)]
#[allow(dead_code)]
#[path = "../tests/support/oracle.rs"]
mod oracle;

/// Internal derived-intermediate allowance for modular multiplication.
///
/// A product of two public 4096-digit operands can be up to 8192 digits.
/// This is **not** a public operand limit: `try_div_rem_euclidean` still
/// rejects any public operand wider than [`MAX_OPERAND_DIGITS`]. The private
/// reducer below enforces this bound independently.
pub(crate) const MAX_INTERNAL_DIVIDEND_DIGITS: usize = 2 * MAX_OPERAND_DIGITS;

/// Private dense base-38 magnitude.
///
/// Invariants: digits in `0..=37`, little-endian, no trailing high-order zero.
/// This type is deliberately private and never mixed with balanced digits.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Dense {
    digits: Vec<u8>,
}

impl Dense {
    fn zero() -> Self {
        Self { digits: Vec::new() }
    }

    fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    fn len(&self) -> usize {
        self.digits.len()
    }

    fn as_slice(&self) -> &[u8] {
        &self.digits
    }

    /// Build a canonical dense value. The digit bound is an internal
    /// invariant; a violation is a programming error and is loud.
    fn from_vec(mut digits: Vec<u8>) -> Self {
        assert!(
            digits.iter().all(|&d| d <= 37),
            "internal: dense digit outside 0..=37"
        );
        while digits.last() == Some(&0) {
            digits.pop();
        }
        Self { digits }
    }

    fn try_clone(&self) -> Result<Self, ArithmeticError> {
        let mut digits = Vec::new();
        digits
            .try_reserve_exact(self.digits.len())
            .map_err(|_| ArithmeticError::AllocationFailed)?;
        digits.extend_from_slice(&self.digits);
        Ok(Self { digits })
    }

    /// Build a canonical dense value from a little-endian digit slice.
    fn from_slice(slice: &[u8]) -> Result<Self, ArithmeticError> {
        let mut digits = Vec::new();
        digits
            .try_reserve_exact(slice.len())
            .map_err(|_| ArithmeticError::AllocationFailed)?;
        digits.extend_from_slice(slice);
        Ok(Self::from_vec(digits))
    }

    /// Numeric comparison. Canonical dense values: longer is larger.
    fn cmp(&self, other: &Self) -> Ordering {
        match self.digits.len().cmp(&other.digits.len()) {
            Ordering::Equal => {
                for i in (0..self.digits.len()).rev() {
                    match self.digits[i].cmp(&other.digits[i]) {
                        Ordering::Equal => {}
                        ordering => return ordering,
                    }
                }
                Ordering::Equal
            }
            ordering => ordering,
        }
    }

    /// Multiply by a single digit `q in 0..=37`.
    fn mul_digit(&self, q: u8) -> Result<Self, ArithmeticError> {
        debug_assert!(q <= 37);
        if q == 0 || self.is_zero() {
            return Ok(Self::zero());
        }
        let cap = self
            .digits
            .len()
            .checked_add(1)
            .ok_or(ArithmeticError::AllocationFailed)?;
        let mut digits: Vec<u8> = Vec::new();
        digits
            .try_reserve_exact(cap)
            .map_err(|_| ArithmeticError::AllocationFailed)?;

        let mut carry: u16 = 0;
        for &d in &self.digits {
            let t = u16::from(d) * u16::from(q) + carry; // <= 1405
            digits.push((t % 38) as u8);
            carry = t / 38; // <= 36
        }
        if carry != 0 {
            digits.push(carry as u8); // <= 36
        }
        Ok(Self::from_vec(digits))
    }

    /// `38*self + d`. In base 38 this is a shift and a low-digit insert;
    /// no per-digit multiplication is needed.
    fn shl_add(&self, d: u8) -> Result<Self, ArithmeticError> {
        debug_assert!(d <= 37);
        let cap = self
            .digits
            .len()
            .checked_add(1)
            .ok_or(ArithmeticError::AllocationFailed)?;
        let mut digits: Vec<u8> = Vec::new();
        digits
            .try_reserve_exact(cap)
            .map_err(|_| ArithmeticError::AllocationFailed)?;
        digits.push(d);
        digits.extend_from_slice(&self.digits);
        Ok(Self::from_vec(digits))
    }

    /// `self -= other`, requiring `self >= other`.
    fn sub_assign(&mut self, other: &Self) {
        debug_assert!(other.len() <= self.len());
        let mut borrow: i16 = 0;
        for i in 0..self.digits.len() {
            let rhs = other.digits.get(i).copied().unwrap_or(0) as i16;
            let mut t = i16::from(self.digits[i]) - rhs - borrow;
            if t < 0 {
                t += 38;
                borrow = 1;
            } else {
                borrow = 0;
            }
            self.digits[i] = t as u8;
        }
        assert_eq!(borrow, 0, "internal: dense subtraction underflow");
        while self.digits.last() == Some(&0) {
            self.digits.pop();
        }
    }

    /// Whether the dense value is even. Zero counts as even.
    fn is_even(&self) -> bool {
        self.digits.first().map_or(true, |&d| d % 2 == 0)
    }

    /// Divide an even dense value by 2. Precondition: `self.is_even()`.
    fn div2(&self) -> Result<Self, ArithmeticError> {
        debug_assert!(self.is_even());
        let mut digits = Vec::new();
        digits
            .try_reserve_exact(self.digits.len())
            .map_err(|_| ArithmeticError::AllocationFailed)?;
        let mut carry: u8 = 0;
        for i in (0..self.digits.len()).rev() {
            let cur = u16::from(carry) * 38 + u16::from(self.digits[i]);
            digits.push((cur / 2) as u8);
            carry = (cur % 2) as u8;
        }
        assert_eq!(carry, 0, "internal: dense div2 on an odd value");
        digits.reverse();
        Ok(Self::from_vec(digits))
    }

    /// Double the dense value in place (`self *= 2`).
    fn mul2(&mut self) {
        let mut carry: u16 = 0;
        for d in &mut self.digits {
            let t = u16::from(*d) * 2 + carry;
            *d = (t % 38) as u8;
            carry = t / 38;
        }
        if carry != 0 {
            self.digits.push(carry as u8);
        }
    }
}

/// Largest `q in 0..=37` with `q*divisor <= r`, returned with `q*divisor`.
///
/// Precondition: `r < 38*divisor`. For `m >= 2` the initial guess is the
/// quotient of the top two/three remainder digits by the top two divisor
/// digits; the exact correction loop needs at most two steps because
/// `|r/D - r_hi/d_hi| < max(d_hi, r_hi)/d_hi^2 < 1.03` for `d_hi >= 38`
/// (see OP 007Q), and is bounded by 37 in any case.
fn select_quotient_digit(
    r: &Dense,
    divisor: &Dense,
) -> Result<(u8, Dense), ArithmeticError> {
    let m = divisor.len();
    debug_assert!(m >= 1);

    // Single-digit divisor: exact from the one or two remainder digits.
    if m == 1 {
        let b = u32::from(divisor.digits[0]);
        let mut r_val = 0u32;
        if let Some(&hi) = r.digits.get(1) {
            r_val += 38 * u32::from(hi);
        }
        if let Some(&lo) = r.digits.first() {
            r_val += u32::from(lo);
        }
        debug_assert!(r.digits.len() <= 2);
        let q = (r_val / b) as u8;
        let product = divisor.mul_digit(q)?;
        return Ok((q, product));
    }

    // Fast path: r < divisor means q = 0.
    if r.cmp(divisor) == Ordering::Less {
        return Ok((0, Dense::zero()));
    }

    let r_len = r.len();
    assert!(
        r_len == m || r_len == m + 1,
        "internal: remainder outside [0, 38*divisor)"
    );
    let d_hi = u32::from(divisor.digits[m - 1]) * 38
        + u32::from(divisor.digits[m - 2]);
    let r_hi = if r_len == m {
        u32::from(r.digits[m - 1]) * 38 + u32::from(r.digits[m - 2])
    } else {
        u32::from(r.digits[m]) * 38 * 38
            + u32::from(r.digits[m - 1]) * 38
            + u32::from(r.digits[m - 2])
    };
    let mut q = (r_hi / d_hi).min(37) as u8;
    let mut product = divisor.mul_digit(q)?;

    let mut corrections: u32 = 0;
    while q > 0 && product.cmp(r) == Ordering::Greater {
        q -= 1;
        product = divisor.mul_digit(q)?;
        corrections += 1;
        debug_assert!(corrections <= 3, "quotient estimate correction bound");
    }
    debug_assert!(product.cmp(r) != Ordering::Greater);
    while q < 37 {
        let next = divisor.mul_digit(q + 1)?;
        if next.cmp(r) == Ordering::Greater {
            break;
        }
        q += 1;
        product = next;
        corrections += 1;
        debug_assert!(corrections <= 3, "quotient estimate correction bound");
    }
    Ok((q, product))
}

/// Dense magnitude division: `dividend = divisor*q + r`, `0 <= r < divisor`.
fn div_rem_dense(
    dividend: &Dense,
    divisor: &Dense,
) -> Result<(Dense, Dense), ArithmeticError> {
    assert!(!divisor.is_zero(), "internal: dense division by zero");

    if dividend.cmp(divisor) == Ordering::Less {
        return Ok((Dense::zero(), dividend.try_clone()?));
    }

    let n = dividend.len();
    let m = divisor.len();
    let q_len = n - m + 1;

    // The first `m - 1` dividend digits cannot produce a non-zero quotient
    // digit: every prefix of fewer than `m` dense digits is less than the
    // `m`-digit divisor. Start the remainder at that top prefix and run the
    // quotient search only for the `q_len = n - m + 1` remaining positions.
    // (For `m == 1` the prefix is empty and `q_len == n`.)
    let mut remainder = Dense::from_slice(&dividend.digits[n - m + 1..])?;
    debug_assert!(remainder.cmp(divisor) == Ordering::Less);

    let mut q_digits: Vec<u8> = Vec::new();
    q_digits
        .try_reserve_exact(q_len)
        .map_err(|_| ArithmeticError::AllocationFailed)?;
    q_digits.resize(q_len, 0);

    for i in (0..q_len).rev() {
        // Bring down dividend digit i. This is `38*r + d`.
        remainder = remainder.shl_add(dividend.digits[i])?;

        let (q_digit, product) = select_quotient_digit(&remainder, divisor)?;
        remainder.sub_assign(&product);

        // Invariant: `0 <= remainder < divisor`. Nonnegativity is by
        // construction (dense digits are unsigned). The strict upper bound
        // follows from `r' < 38*B` and the exact quotient-digit search:
        // `r' - q*B < B` because `q` is the largest digit with `q*B <= r'`.
        // This is a release assertion: no valid input can violate it.
        assert!(
            remainder.cmp(divisor) == Ordering::Less,
            "dense remainder invariant broken"
        );

        // Quotient digit i is at position i; the quotient has `q_len`
        // positions, and `Dense::from_vec` trims a zero top digit.
        q_digits[i] = q_digit;
    }

    Ok((Dense::from_vec(q_digits), remainder))
}

/// Euclidean gcd of two u64 values.
fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// GCD when `small` is nonzero and has at most three balanced digits
/// (value in `[-26676, 28158]`). Reduces `big` modulo `|small|` with a
/// balanced digit walk and finishes with a u64 Euclidean gcd.
fn small_gcd(small: &WideBalanced38, big: &WideBalanced38) -> WideBalanced38 {
    let mut value: i64 = 0;
    let mut place: i64 = 1;
    for &d in small.as_digits() {
        value += i64::from(d) * place;
        place *= 38;
    }
    let s = value.unsigned_abs();
    debug_assert!(s != 0);
    let m = s as i64;
    let mut r: i64 = 0;
    for &d in big.as_digits().iter().rev() {
        r = (r * 38 + i64::from(d)).rem_euclid(m);
    }
    let g = gcd_u64(r.unsigned_abs(), s);
    WideBalanced38::from_i128(i128::from(g))
}

/// Binary gcd of two nonnegative dense magnitudes. Returns canonical dense.
///
/// Removes common factors of two, keeps `a` odd, and repeatedly strips twos
/// from `b`, swaps so `a <= b`, and subtracts. Only halving, doubling and
/// subtraction are used; there is no dense long division in the loop.
fn gcd_dense(mut a: Dense, mut b: Dense) -> Result<Dense, ArithmeticError> {
    if a.is_zero() {
        return Ok(b);
    }
    if b.is_zero() {
        return Ok(a);
    }
    let mut shift: usize = 0;
    while a.is_even() && b.is_even() {
        a = a.div2()?;
        b = b.div2()?;
        shift += 1;
    }
    while a.is_even() {
        a = a.div2()?;
    }
    loop {
        while b.is_even() {
            b = b.div2()?;
        }
        if a.cmp(&b) == Ordering::Greater {
            std::mem::swap(&mut a, &mut b);
        }
        b.sub_assign(&a);
        if b.is_zero() {
            break;
        }
    }
    for _ in 0..shift {
        a.mul2();
    }
    Ok(a)
}

/// Convert a canonical nonnegative balanced value to dense digits.
///
/// Recurrence: `t = d_i + borrow`, `m_i = t mod 38`,
/// `borrow' = (t - m_i)/38`. Since `d_i in [-18,19]` and
/// `borrow in {-1,0}`, `t in [-19,19]`; therefore `m_i in [0,37]` and
/// `borrow' in {-1,0}`. For a nonnegative value the final borrow is zero
/// (the value is `< 38^n`), so the resulting dense digits represent the
/// same value.
fn balanced_to_dense(value: &WideBalanced38) -> Result<Dense, ArithmeticError> {
    debug_assert!(!value.is_negative());
    let cap = value
        .len()
        .checked_add(1)
        .ok_or(ArithmeticError::AllocationFailed)?;
    let mut digits: Vec<u8> = Vec::new();
    digits
        .try_reserve_exact(cap)
        .map_err(|_| ArithmeticError::AllocationFailed)?;

    let mut borrow: i16 = 0;
    for &d in value.as_digits() {
        let t = i16::from(d) + borrow; // [-19, 19]
        let m = t.rem_euclid(38); // [0, 37]
        digits.push(m as u8);
        borrow = (t - m) / 38; // {-1, 0}
    }
    assert_eq!(
        borrow, 0,
        "internal: nonnegative magnitude left a dense borrow"
    );
    Ok(Dense::from_vec(digits))
}

/// Crate-private dense digits of a nonnegative value.
///
/// Reuses [`balanced_to_dense`] and moves out its little-endian digits
/// (`0..=37`). The caller must ensure `value` is nonnegative. This helper is
/// not public and must not be re-exported.
pub(crate) fn try_dense_digits(
    value: &WideBalanced38,
) -> Result<Vec<u8>, ArithmeticError> {
    assert!(
        !value.is_negative(),
        "internal: dense exponent digits require a nonnegative value"
    );
    let dense = balanced_to_dense(value)?;
    Ok(dense.digits)
}

/// Crate-private bridge: dense digits (little-endian, `0..=37`) to a
/// canonical balanced value. The compact string parser uses this so the
/// dense/balanced conversion stays in one place.
pub(crate) fn try_from_dense_digits(
    digits: Vec<u8>,
) -> Result<WideBalanced38, ArithmeticError> {
    dense_to_balanced(&Dense::from_vec(digits))
}

/// Convert dense digits to a canonical balanced value.
///
/// Recurrence: `t = m_i + carry`, `r = t mod 38`,
/// `d_i = r` if `r <= 19` else `r - 38`, `carry' = (t - d_i)/38`.
/// `t in [0,38]`, so `r in [0,37]`, `d_i in [-18,19]`, and
/// `carry' in {0,1}`. A final carry 1 becomes a new high digit 1.
fn dense_to_balanced(dense: &Dense) -> Result<WideBalanced38, ArithmeticError> {
    let cap = dense
        .len()
        .checked_add(1)
        .ok_or(ArithmeticError::AllocationFailed)?;
    let mut digits: Vec<i8> = Vec::new();
    digits
        .try_reserve_exact(cap)
        .map_err(|_| ArithmeticError::AllocationFailed)?;

    let mut carry: i16 = 0;
    for &m in dense.as_slice() {
        let t = i16::from(m) + carry; // [0, 38]
        let r = t.rem_euclid(38); // [0, 37]
        let d: i8 = if r <= 19 { r as i8 } else { r as i8 - 38 };
        digits.push(d);
        carry = (t - i16::from(d)) / 38; // {0, 1}
    }
    if carry != 0 {
        debug_assert_eq!(carry, 1);
        digits.push(carry as i8);
    }
    WideBalanced38::try_from_canonical(digits)
}

/// Fallible construction of the canonical value 1.
///
/// This deliberately avoids [`WideBalanced38::from_i128`], whose small
/// `Vec::with_capacity(25)` is an infallible allocation. The division path
/// must be able to report [`ArithmeticError::AllocationFailed`] instead.
pub(crate) fn fallible_one() -> Result<WideBalanced38, ArithmeticError> {
    let mut digits: Vec<i8> = Vec::new();
    digits
        .try_reserve_exact(1)
        .map_err(|_| ArithmeticError::AllocationFailed)?;
    digits.push(1);
    WideBalanced38::try_from_canonical(digits)
}

/// Crate-private remainder for a derived wide dividend.
///
/// Preconditions: `dividend` is nonnegative and `divisor` is positive. The
/// public modular path guarantees this by reducing operands first and taking
/// `|modulus|`. The bounds are enforced here independently:
/// `dividend.len() <= 2 * MAX_OPERAND_DIGITS`, `divisor.len() <= MAX_OPERAND_DIGITS`.
///
/// This is the only entry point allowed to see a dividend wider than the public
/// 4096-digit policy. It is crate-private and must not be re-exported.
pub(crate) fn try_rem_wide(
    dividend: &WideBalanced38,
    divisor: &WideBalanced38,
) -> Result<WideBalanced38, ArithmeticError> {
    if divisor.is_zero() {
        return Err(ArithmeticError::DivisionByZero);
    }
    if divisor.len() > MAX_OPERAND_DIGITS {
        return Err(ArithmeticError::OperandTooLong {
            digits: divisor.len(),
            limit: MAX_OPERAND_DIGITS,
        });
    }
    if dividend.len() > MAX_INTERNAL_DIVIDEND_DIGITS {
        return Err(ArithmeticError::OperandTooLong {
            digits: dividend.len(),
            limit: MAX_INTERNAL_DIVIDEND_DIGITS,
        });
    }
    assert!(
        !dividend.is_negative(),
        "internal: wide reduction requires a nonnegative dividend"
    );
    assert!(
        !divisor.is_negative(),
        "internal: wide reduction requires a positive divisor"
    );

    let dense_dividend = balanced_to_dense(dividend)?;
    let dense_divisor = balanced_to_dense(divisor)?;
    let (_quotient, remainder) = div_rem_dense(&dense_dividend, &dense_divisor)?;
    dense_to_balanced(&remainder)
}

/// Euclidean division when `divisor` is nonzero and has at most three
/// balanced digits (magnitude in `1..=28158`). One-pass dense division by
/// the scalar magnitude; no per-digit quotient search or `shl_add`.
fn div_rem_small(
    dividend: &WideBalanced38,
    divisor: &WideBalanced38,
) -> Result<(WideBalanced38, WideBalanced38), ArithmeticError> {
    let mut dv: i64 = 0;
    let mut place: i64 = 1;
    for &d in divisor.as_digits() {
        dv += i64::from(d) * place;
        place *= 38;
    }
    let b_abs = dv.unsigned_abs();
    debug_assert!(b_abs != 0);
    let divisor_negative = dv < 0;

    if b_abs == 1 {
        let magnitude = dividend.try_abs()?;
        let q = if dividend.is_negative() ^ divisor_negative {
            magnitude.try_neg()?
        } else {
            magnitude
        };
        return Ok((q, WideBalanced38::from_i128(0)));
    }

    let dividend_negative = dividend.is_negative();
    let magnitude = dividend.try_abs()?;
    let dense = balanced_to_dense(&magnitude)?;
    let mut q_digits: Vec<u8> = Vec::new();
    q_digits
        .try_reserve_exact(dense.len())
        .map_err(|_| ArithmeticError::AllocationFailed)?;
    let mut rem: u64 = 0;
    for &digit in dense.as_slice().iter().rev() {
        let cur = rem * 38 + u64::from(digit);
        q_digits.push((cur / b_abs) as u8);
        rem = cur % b_abs;
    }
    q_digits.reverse();
    let q0 = dense_to_balanced(&Dense::from_vec(q_digits))?;
    let one = WideBalanced38::from_i128(1);
    let (mut q, r) = if !dividend_negative {
        (q0, WideBalanced38::from_i128(i128::from(rem)))
    } else if rem == 0 {
        (q0.try_neg()?, WideBalanced38::from_i128(0))
    } else {
        let q_plus = q0.try_add(&one)?;
        let q = q_plus.try_neg()?;
        (q, WideBalanced38::from_i128(i128::from(b_abs - rem)))
    };
    if divisor_negative {
        q = q.try_neg()?;
    }
    Ok((q, r))
}

/// Pure length policy, checked before any allocation.
fn width_error(dividend_len: usize, divisor_len: usize) -> Option<ArithmeticError> {
    let longest = dividend_len.max(divisor_len);
    if longest > MAX_OPERAND_DIGITS {
        Some(ArithmeticError::OperandTooLong {
            digits: longest,
            limit: MAX_OPERAND_DIGITS,
        })
    } else {
        None
    }
}

impl WideBalanced38 {
    /// Euclidean division: `self = divisor*q + r`, `0 <= r < |divisor|`.
    ///
    /// Both outputs are canonical. The division is Euclidean, not
    /// truncating.
    ///
    /// # Errors
    ///
    /// - [`ArithmeticError::DivisionByZero`] if `divisor` is zero;
    /// - [`ArithmeticError::OperandTooLong`] if either operand exceeds the
    ///   practical operand policy;
    /// - [`ArithmeticError::AllocationFailed`] if a working buffer cannot be
    ///   allocated.
    ///
    /// # Complexity
    ///
    /// `O((n - m + 1) * m)` digit operations plus a constant factor for the
    /// binary search, where `n` and `m` are the operand lengths.
    pub fn try_div_rem_euclidean(
        &self,
        divisor: &Self,
    ) -> Result<(Self, Self), ArithmeticError> {
        // 1. Zero divisor: no allocation.
        if divisor.is_zero() {
            return Err(ArithmeticError::DivisionByZero);
        }

        // 2. Practical operand policy: no allocation.
        if let Some(error) = width_error(self.len(), divisor.len()) {
            return Err(error);
        }

        // 3. Zero dividend.
        if self.is_zero() {
            return Ok((Self::zero(), Self::zero()));
        }

        // 3b. Small-divisor fast path (at most three balanced digits).
        if divisor.len() <= 3 {
            return div_rem_small(self, divisor);
        }

        let dividend_negative = self.is_negative();
        let divisor_negative = divisor.is_negative();
        let magnitude_a = self.try_abs()?;
        let magnitude_b = divisor.try_abs()?;

        // 4. Unsigned magnitudes: A = B*q0 + r0, 0 <= r0 < B.
        let (q0, r0) = if magnitude_a.cmp_signed(&magnitude_b) == Ordering::Less {
            (Self::zero(), magnitude_a)
        } else {
            let dense_a = balanced_to_dense(&magnitude_a)?;
            let dense_b = balanced_to_dense(&magnitude_b)?;
            let (dense_q, dense_r) = div_rem_dense(&dense_a, &dense_b)?;
            (
                dense_to_balanced(&dense_q)?,
                dense_to_balanced(&dense_r)?,
            )
        };

        // 5. Signed Euclidean fixup.
        let divisor_sign: i8 = if divisor_negative { -1 } else { 1 };

        if !dividend_negative {
            // a >= 0: q = sb*q0, r = r0.
            let q = if divisor_sign < 0 {
                q0.try_neg()?
            } else {
                q0
            };
            Ok((q, r0))
        } else if r0.is_zero() {
            // a < 0, exact: q = -sb*q0, r = 0.
            let q = if divisor_sign < 0 {
                q0
            } else {
                q0.try_neg()?
            };
            Ok((q, r0))
        } else {
            // a < 0, r0 > 0:
            //   -A = -B*q0 - r0 = b*(-sb*(q0+1)) + (B-r0).
            let one = fallible_one()?;
            let q0_plus_one = q0.try_add(&one)?;
            let q = if divisor_sign < 0 {
                q0_plus_one
            } else {
                q0_plus_one.try_neg()?
            };
            let r = magnitude_b.try_sub(&r0)?;
            Ok((q, r))
        }
    }

    /// Greatest common divisor of `self` and `other`, as a canonical
    /// nonnegative value.
    ///
    /// `gcd(0, 0) = 0`, `gcd(a, 0) = |a|`, and the sign of either operand is
    /// ignored. Uses a dense base-38 binary gcd (halving, subtraction and
    /// comparison only) after one conversion of each magnitude.
    ///
    /// # Errors
    ///
    /// - [`ArithmeticError::OperandTooLong`] if either operand exceeds the
    ///   practical operand policy;
    /// - [`ArithmeticError::AllocationFailed`] if a working buffer cannot be
    ///   allocated.
    pub fn try_gcd(&self, other: &Self) -> Result<Self, ArithmeticError> {
        let limit = MAX_OPERAND_DIGITS;
        if self.len() > limit {
            return Err(ArithmeticError::OperandTooLong {
                digits: self.len(),
                limit,
            });
        }
        if other.len() > limit {
            return Err(ArithmeticError::OperandTooLong {
                digits: other.len(),
                limit,
            });
        }
        if self.is_zero() {
            return other.try_abs();
        }
        if other.is_zero() {
            return self.try_abs();
        }
        // Small-operand fast path: at most three balanced digits fit in
        // i64; reduce the other operand modulo it by a digit walk.
        if self.len() <= 3 {
            return Ok(small_gcd(self, other));
        }
        if other.len() <= 3 {
            return Ok(small_gcd(other, self));
        }
        let a = if self.is_negative() {
            self.try_abs()?
        } else {
            self.clone()
        };
        let b = if other.is_negative() {
            other.try_abs()?
        } else {
            other.clone()
        };
        let dense_a = balanced_to_dense(&a)?;
        let dense_b = balanced_to_dense(&b)?;
        let dense_g = gcd_dense(dense_a, dense_b)?;
        dense_to_balanced(&dense_g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_policy_boundaries() {
        assert!(width_error(MAX_OPERAND_DIGITS, 1).is_none());
        assert!(width_error(1, MAX_OPERAND_DIGITS).is_none());
        assert!(matches!(
            width_error(MAX_OPERAND_DIGITS + 1, 1),
            Some(ArithmeticError::OperandTooLong { digits, limit })
                if digits == MAX_OPERAND_DIGITS + 1 && limit == MAX_OPERAND_DIGITS
        ));
        assert!(matches!(
            width_error(1, MAX_OPERAND_DIGITS + 1),
            Some(ArithmeticError::OperandTooLong { .. })
        ));
        assert_eq!(MAX_OPERAND_DIGITS, crate::MAX_MULTIPLICAND_DIGITS);
    }

    #[test]
    fn balanced_dense_round_trip() {
        let mut cases: Vec<Vec<i8>> = vec![
            vec![],
            vec![1],
            vec![18],
            vec![19],
            vec![-18, 1],      // 20: negative digit inside a positive value
            vec![0, 0, 1],     // 1444: interior zeros
            vec![-1, 0, 0, 1], // 38^3 - 1: long negative run
            vec![19, 19, 19],
        ];

        // Powers of 38 and neighbours.
        for k in 0u32..=8 {
            let p = 38i128.pow(k);
            for delta in [-1i128, 0, 1] {
                let v = p + delta;
                if v >= 0 {
                    cases.push(WideBalanced38::from_i128(v).as_digits().to_vec());
                }
            }
        }

        // Maximum permitted width: all-positive and long-negative-digit forms.
        cases.push(vec![19; 4096]);
        let mut negative_run = vec![-18; 4095];
        negative_run.push(1);
        cases.push(negative_run);

        for digits in cases {
            let balanced = WideBalanced38::try_from_digits(digits).unwrap();
            if balanced.is_negative() {
                continue;
            }
            let dense = balanced_to_dense(&balanced).unwrap();
            let back = dense_to_balanced(&dense).unwrap();
            assert_eq!(back, balanced);
        }
    }

    #[test]
    fn wide_remainder_bounds() {
        let one = WideBalanced38::try_from_digits(vec![1]).unwrap();
        let at_limit = WideBalanced38::try_from_digits(vec![
            19;
            MAX_INTERNAL_DIVIDEND_DIGITS
        ])
        .unwrap();
        assert!(try_rem_wide(&at_limit, &one).unwrap().is_zero());

        let over = WideBalanced38::try_from_digits(vec![
            19;
            MAX_INTERNAL_DIVIDEND_DIGITS + 1
        ])
        .unwrap();
        assert!(matches!(
            try_rem_wide(&over, &one),
            Err(ArithmeticError::OperandTooLong { digits, limit })
                if digits == MAX_INTERNAL_DIVIDEND_DIGITS + 1
                    && limit == MAX_INTERNAL_DIVIDEND_DIGITS
        ));

        let over_divisor = WideBalanced38::try_from_digits(vec![
            19;
            MAX_OPERAND_DIGITS + 1
        ])
        .unwrap();
        assert!(matches!(
            try_rem_wide(&one, &over_divisor),
            Err(ArithmeticError::OperandTooLong { digits, limit })
                if digits == MAX_OPERAND_DIGITS + 1
                    && limit == MAX_OPERAND_DIGITS
        ));

        assert_eq!(
            try_rem_wide(&one, &WideBalanced38::zero()),
            Err(ArithmeticError::DivisionByZero)
        );
        println!("CASES div.wide_rem_bounds = 4");
    }

    #[test]
    fn dense_division_small_cases() {
        let cases: &[(i128, i128)] = &[(20, 3), (1444, 38), (38, 38), (37, 1)];
        for &(a, b) in cases {
            let aa = WideBalanced38::from_i128(a);
            let bb = WideBalanced38::from_i128(b);
            let (q, r) = aa.try_div_rem_euclidean(&bb).unwrap();
            assert_eq!(q.checked_to_i128(), Some(a / b), "{a}/{b}");
            assert_eq!(r.checked_to_i128(), Some(a % b), "{a}/{b}");
        }
    }
}

/// Test-only access to the private dense helpers.
///
/// Nothing here changes production behaviour; the module is compiled only
/// under `cfg(test)`.
#[cfg(test)]
mod div_adversarial_dense {
    use super::*;
    use super::oracle::Oracle;

    fn add_one(a: &Dense) -> Dense {
        let mut digits = a.as_slice().to_vec();
        let mut carry = 1u16;
        for d in digits.iter_mut() {
            let t = u16::from(*d) + carry;
            *d = (t % 38) as u8;
            carry = t / 38;
            if carry == 0 {
                break;
            }
        }
        if carry != 0 {
            digits.push(carry as u8);
        }
        Dense::from_vec(digits)
    }

    fn sub_one(a: &Dense) -> Dense {
        assert!(!a.is_zero(), "sub_one requires a positive dense value");
        let mut digits = a.as_slice().to_vec();
        let mut borrow = 1i16;
        for d in digits.iter_mut() {
            let mut t = i16::from(*d) - borrow;
            if t < 0 {
                t += 38;
                borrow = 1;
            } else {
                borrow = 0;
            }
            *d = t as u8;
            if borrow == 0 {
                break;
            }
        }
        assert_eq!(borrow, 0, "sub_one underflow");
        Dense::from_vec(digits)
    }

    fn add_dense(a: &Dense, b: &Dense) -> Dense {
        let n = a.len().max(b.len());
        let mut digits = Vec::with_capacity(n + 1);
        let mut carry = 0u16;
        for i in 0..n {
            let t = u16::from(a.as_slice().get(i).copied().unwrap_or(0))
                + u16::from(b.as_slice().get(i).copied().unwrap_or(0))
                + carry;
            digits.push((t % 38) as u8);
            carry = t / 38;
        }
        if carry != 0 {
            digits.push(carry as u8);
        }
        Dense::from_vec(digits)
    }

    /// All non-zero dense divisors of width 1 or 2.
    fn dense_divisors() -> Vec<Dense> {
        let mut out = Vec::new();
        for d in 1..=37u8 {
            out.push(Dense::from_vec(vec![d]));
        }
        for hi in 1..=37u8 {
            for lo in 0..=37u8 {
                out.push(Dense::from_vec(vec![lo, hi]));
            }
        }
        out
    }

    fn expected_quotient_digit(r: &Dense, divisor: &Dense) -> u8 {
        for q in 0..=37u8 {
            let lower = divisor.mul_digit(q).unwrap();
            if lower.cmp(r) == Ordering::Greater {
                continue;
            }
            let upper = if q == 37 {
                add_dense(&divisor.mul_digit(37).unwrap(), divisor)
            } else {
                divisor.mul_digit(q + 1).unwrap()
            };
            if r.cmp(&upper) == Ordering::Less {
                return q;
            }
        }
        panic!("remainder outside [0, 38*divisor)");
    }

    fn boundary_remainders(divisor: &Dense, q: u8) -> Vec<Dense> {
        let qb = divisor.mul_digit(q).unwrap();
        let mut rs = vec![qb.clone(), add_one(&qb)];
        let upper_minus_one = if q == 37 {
            let upper = add_dense(&divisor.mul_digit(37).unwrap(), divisor);
            sub_one(&upper)
        } else {
            let upper = divisor.mul_digit(q + 1).unwrap();
            sub_one(&upper)
        };
        rs.push(upper_minus_one);
        if q > 0 {
            rs.push(sub_one(&qb));
        }
        rs.sort_by(|a, b| a.cmp(b));
        rs.dedup();
        // The helper's domain is [0, 38*B). For q = 37 the boundary
        // q*B + 1 can equal 38*B when B = 1; that case is out of domain and
        // must not be fed to the subject or the expected-value scanner.
        let domain = add_dense(&divisor.mul_digit(37).unwrap(), divisor);
        rs.retain(|r| r.cmp(&domain) == Ordering::Less);
        rs
    }

    #[test]
    fn div_adversarial_dense_quotient_digit_boundaries() {
        let divisors = dense_divisors();
        let mut cases = 0u64;
        for divisor in &divisors {
            for q in 0..=37u8 {
                for r in boundary_remainders(divisor, q) {
                    let (got, product) =
                        select_quotient_digit(&r, divisor).unwrap();
                    let expected = expected_quotient_digit(&r, divisor);
                    assert_eq!(
                        got,
                        expected,
                        "q={q} r={:?} divisor={:?}",
                        r.as_slice(),
                        divisor.as_slice()
                    );
                    assert_eq!(
                        product,
                        divisor.mul_digit(got).unwrap(),
                        "product q={q} r={:?} divisor={:?}",
                        r.as_slice(),
                        divisor.as_slice()
                    );
                    cases += 1;
                }
            }
        }
        println!("CASES div_adversarial.dense_quotient = {cases}");
    }

    #[test]
    fn div_adversarial_dense_division_boundaries() {
        let divisors = dense_divisors();
        let mut cases = 0u64;
        for divisor in &divisors {
            let b_minus_one = sub_one(divisor);
            for q in 0..=37u8 {
                let qb = divisor.mul_digit(q).unwrap();
                let remainders = if b_minus_one.is_zero() {
                    vec![Dense::zero()]
                } else {
                    vec![Dense::zero(), add_one(&Dense::zero()), b_minus_one.clone()]
                };
                for r in remainders {
                    let dividend = add_dense(&qb, &r);
                    let expected_q = Dense::from_vec(vec![q]);
                    let (got_q, got_r) =
                        div_rem_dense(&dividend, divisor).unwrap();
                    assert_eq!(
                        got_q, expected_q,
                        "divisor={:?} q={q} r={:?}",
                        divisor.as_slice(),
                        r.as_slice()
                    );
                    assert_eq!(
                        got_r, r,
                        "divisor={:?} q={q}",
                        divisor.as_slice()
                    );
                    cases += 1;
                }
            }
        }
        println!("CASES div_adversarial.dense_division = {cases}");
    }

    /// Long divisors with top digit 1 and trailing 37s (worst case for a
    /// one-digit estimate), top 1/second 0, and top 37/37 with zero lower
    /// digits. Exercises the estimate + correction path at every boundary.
    fn long_divisors() -> Vec<Dense> {
        let mut out = Vec::new();
        // Top digit 1, all lower digits 37.
        for m in [3usize, 4, 8, 16] {
            let mut digits = vec![37u8; m];
            digits[m - 1] = 1;
            out.push(Dense::from_vec(digits));
        }
        // Top digit 1, second digit 0, lower digits 37.
        for m in [3usize, 4, 8] {
            let mut digits = vec![37u8; m];
            digits[m - 1] = 1;
            digits[m - 2] = 0;
            out.push(Dense::from_vec(digits));
        }
        // Top two digits 37/37, lower digits 0.
        for m in [3usize, 4, 8] {
            let mut digits = vec![0u8; m];
            digits[m - 1] = 37;
            digits[m - 2] = 37;
            out.push(Dense::from_vec(digits));
        }
        out
    }

    #[test]
    fn div_adversarial_long_divisor_quotient_digits() {
        let mut cases = 0u64;
        for divisor in &long_divisors() {
            let b_minus_one = sub_one(divisor);
            for q in 0..=37u8 {
                for r in boundary_remainders(divisor, q) {
                    let (got, product) =
                        select_quotient_digit(&r, divisor).unwrap();
                    let expected = expected_quotient_digit(&r, divisor);
                    assert_eq!(
                        got,
                        expected,
                        "long q={q} r={:?} divisor={:?}",
                        r.as_slice(),
                        divisor.as_slice()
                    );
                    assert_eq!(
                        product,
                        divisor.mul_digit(got).unwrap(),
                        "long product q={q} divisor={:?}",
                        divisor.as_slice()
                    );
                    cases += 1;
                }

                // q*D, q*D+1 and (q+1)*D-1 through div_rem_dense.
                let qb = divisor.mul_digit(q).unwrap();
                for r in [
                    Dense::zero(),
                    add_one(&Dense::zero()),
                    b_minus_one.clone(),
                ] {
                    let dividend = add_dense(&qb, &r);
                    let (got_q, got_r) =
                        div_rem_dense(&dividend, divisor).unwrap();
                    assert_eq!(
                        got_q,
                        Dense::from_vec(vec![q]),
                        "long div q={q} divisor={:?}",
                        divisor.as_slice()
                    );
                    assert_eq!(
                        got_r,
                        r,
                        "long rem q={q} divisor={:?}",
                        divisor.as_slice()
                    );
                    cases += 1;
                }

                // q*D - 1 = (q-1)*D + (D-1) for q > 0.
                if q > 0 {
                    let dividend = sub_one(&qb);
                    let (got_q, got_r) =
                        div_rem_dense(&dividend, divisor).unwrap();
                    assert_eq!(
                        got_q,
                        Dense::from_vec(vec![q - 1]),
                        "long div-1 q={q} divisor={:?}",
                        divisor.as_slice()
                    );
                    assert_eq!(
                        got_r,
                        b_minus_one,
                        "long rem-1 q={q} divisor={:?}",
                        divisor.as_slice()
                    );
                    cases += 1;
                }
            }
        }
        println!("CASES div_adversarial.long_divisor_quotient = {cases}");
    }

    #[test]
    fn div_adversarial_long_divisor_oracle() {
        let mut cases = 0u64;
        for m in [3usize, 4, 8, 16] {
            // Dense digits [37, ..., 37, 1] = 2*38^(m-1) - 1.
            let mut p = WideBalanced38::from_i128(1);
            let base = WideBalanced38::from_i128(38);
            for _ in 0..(m - 1) {
                p = p.try_mul(&base).unwrap();
            }
            let divisor = p
                .try_mul(&WideBalanced38::from_i128(2))
                .unwrap()
                .try_sub(&WideBalanced38::from_i128(1))
                .unwrap();
            assert_eq!(divisor.len(), m);

            for k in 0..8u64 {
                let width = m + 1 + (k as usize % 3);
                let dividend =
                    positive_wide(width, 20261214 + m as u64 * 100 + k);
                let got = dividend.try_rem_euclidean(&divisor).unwrap();
                let expected = Oracle::rem_euclidean(
                    &Oracle::from_digits(dividend.as_digits()),
                    &Oracle::from_digits(divisor.as_digits()),
                )
                .unwrap();
                assert_eq!(
                    Oracle::from_digits(got.as_digits()),
                    expected,
                    "long oracle rem m={m} k={k}"
                );

                let (q, r) =
                    dividend.try_div_rem_euclidean(&divisor).unwrap();
                let reconstructed = divisor
                    .try_mul(&q)
                    .unwrap()
                    .try_add(&r)
                    .unwrap();
                assert_eq!(
                    reconstructed, dividend,
                    "long oracle reconstruct m={m} k={k}"
                );
                assert_eq!(
                    Oracle::from_digits(r.as_digits()),
                    expected,
                    "long oracle r m={m} k={k}"
                );
                cases += 1;
            }
        }
        println!("CASES div_adversarial.long_divisor_oracle = {cases}");
    }

    #[test]
    fn dense_div2_mul2_roundtrip() {
        let mut cases = 0u64;
        for n in 0u32..500 {
            let w = WideBalanced38::from_i128(i128::from(n));
            let d = balanced_to_dense(&w).unwrap();
            if d.is_even() {
                let half = d.div2().unwrap();
                let mut back = half.clone();
                back.mul2();
                assert_eq!(back, d, "n={n}");
                cases += 1;
            }
        }
        let mut big = WideBalanced38::from_i128(2);
        let base = WideBalanced38::from_i128(38);
        for _ in 0..40 {
            big = big.try_mul(&base).unwrap();
        }
        let d = balanced_to_dense(&big).unwrap();
        let half = d.div2().unwrap();
        let mut back = half.clone();
        back.mul2();
        assert_eq!(back, d);
        cases += 1;
        println!("CASES dense.div2_mul2 = {cases}");
    }

    #[test]
    fn gcd_small_signs_and_shifts() {
        let g = |n: i128| WideBalanced38::from_i128(n);
        let cases = [
            (0, 0, 0),
            (0, 5, 5),
            (5, 0, 5),
            (12, 18, 6),
            (-12, 18, 6),
            (12, -18, 6),
            (-12, -18, 6),
            (17, 13, 1),
            (38, 57, 19),
            (1, 1, 1),
            (-1, 1, 1),
            (144, 144, 144),
            (7, 0, 7),
        ];
        for (a, b, want) in cases {
            assert_eq!(g(a).try_gcd(&g(b)).unwrap(), g(want), "a={a} b={b}");
            assert_eq!(g(b).try_gcd(&g(a)).unwrap(), g(want), "comm a={a} b={b}");
        }
        for a in 0..=30u32 {
            for b in 0..=30u32 {
                let va = g(1i128 << a);
                let vb = g(1i128 << b);
                let want = g(1i128 << a.min(b));
                assert_eq!(va.try_gcd(&vb).unwrap(), want, "a={a} b={b}");
            }
        }
        let mut fa = g(1);
        let mut fb = g(1);
        for _ in 0..60 {
            let c = fa.try_add(&fb).unwrap();
            fa = fb;
            fb = c;
        }
        assert_eq!(fa.try_gcd(&fb).unwrap(), g(1));
    }

    fn oracle_gcd(mut a: Oracle, mut b: Oracle) -> Oracle {
        let zero = Oracle::zero();
        while b.cmp_value(&zero) != Ordering::Equal {
            let r = Oracle::rem_euclidean(&a, &b).unwrap();
            a = b;
            b = r;
        }
        a
    }

    #[test]
    fn gcd_random_oracle() {
        let widths = [1usize, 2, 3, 25, 100, 512];
        let mut cases = 0u64;
        for (ia, &wa) in widths.iter().enumerate() {
            for (ib, &wb) in widths.iter().enumerate() {
                for k in 0..3u64 {
                    let a = positive_wide(
                        wa,
                        2026121400 + (ia as u64) * 1000 + (ib as u64) * 100 + k,
                    );
                    let b = positive_wide(
                        wb,
                        2026121499 + (ia as u64) * 1000 + (ib as u64) * 100 + k,
                    );
                    let got = a.try_gcd(&b).unwrap();
                    let expected = oracle_gcd(
                        Oracle::from_digits(a.as_digits()),
                        Oracle::from_digits(b.as_digits()),
                    );
                    assert_eq!(
                        Oracle::from_digits(got.as_digits()),
                        expected,
                        "wa={wa} wb={wb} k={k}"
                    );
                    let (qa, ra) = a.try_div_rem_euclidean(&got).unwrap();
                    let (qb, rb) = b.try_div_rem_euclidean(&got).unwrap();
                    assert!(ra.is_zero() && rb.is_zero(), "division wa={wa} wb={wb}");
                    let one = WideBalanced38::from_i128(1);
                    assert_eq!(qa.try_gcd(&qb).unwrap(), one, "coprime quotients");
                    cases += 1;
                }
            }
        }
        println!("CASES gcd.random_oracle = {cases}");
    }

    #[test]
    fn gcd_width_policy() {
        let over = positive_wide(MAX_OPERAND_DIGITS + 1, 7);
        let one = WideBalanced38::from_i128(1);
        assert!(matches!(
            over.try_gcd(&one),
            Err(ArithmeticError::OperandTooLong { digits, limit })
                if digits == MAX_OPERAND_DIGITS + 1 && limit == MAX_OPERAND_DIGITS
        ));
        assert!(matches!(
            one.try_gcd(&over),
            Err(ArithmeticError::OperandTooLong { digits, limit })
                if digits == MAX_OPERAND_DIGITS + 1 && limit == MAX_OPERAND_DIGITS
        ));
        assert_eq!(one.try_gcd(&one).unwrap(), one);
    }

    #[test]
    fn div_small_divisor_oracle() {
        let mut cases = 0u64;
        let divisor_widths = [1usize, 2, 3];
        let dividend_widths = [1usize, 2, 3, 25, 100, 512];
        for (di, &dw) in divisor_widths.iter().enumerate() {
            for (ai, &aw) in dividend_widths.iter().enumerate() {
                for k in 0..3u64 {
                    let a = positive_wide(
                        aw,
                        2026121400 + (di as u64) * 1000 + (ai as u64) * 100 + k,
                    );
                    let b = positive_wide(
                        dw,
                        2026121499 + (di as u64) * 1000 + (ai as u64) * 100 + k,
                    );
                    for (a_neg, b_neg) in [(false, false), (true, false), (false, true), (true, true)] {
                        let aa = if a_neg { a.try_neg().unwrap() } else { a.clone() };
                        let bb = if b_neg { b.try_neg().unwrap() } else { b.clone() };
                        let (q, r) = aa.try_div_rem_euclidean(&bb).unwrap();
                        let oa = Oracle::from_digits(aa.as_digits());
                        let ob = Oracle::from_digits(bb.as_digits());
                        let (oq, or) = Oracle::div_rem_euclidean(&oa, &ob).unwrap();
                        assert_eq!(
                            Oracle::from_digits(q.as_digits()),
                            oq,
                            "q dw={dw} aw={aw} k={k} neg=({a_neg},{b_neg})"
                        );
                        assert_eq!(
                            Oracle::from_digits(r.as_digits()),
                            or,
                            "r dw={dw} aw={aw} k={k} neg=({a_neg},{b_neg})"
                        );
                        cases += 1;
                    }
                    // Exact multiples.
                    for q0 in [-5i128, -1, 0, 1, 5, 37] {
                        let qv = WideBalanced38::from_i128(q0);
                        let prod = b.try_mul(&qv).unwrap();
                        let (q, r) = prod.try_div_rem_euclidean(&b).unwrap();
                        assert_eq!(q, qv, "exact q dw={dw} q0={q0}");
                        assert!(r.is_zero(), "exact r dw={dw} q0={q0}");
                        cases += 1;
                    }
                    // Zero dividend.
                    let z = WideBalanced38::from_i128(0);
                    let (q, r) = z.try_div_rem_euclidean(&b).unwrap();
                    assert!(q.is_zero() && r.is_zero());
                    cases += 1;
                }
            }
        }
        println!("CASES div.small_divisor_oracle = {cases}");
    }

    fn next_u64(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn positive_wide(width: usize, seed: u64) -> WideBalanced38 {
        let mut state = seed;
        let mut digits: Vec<i8> = (0..width)
            .map(|_| ((next_u64(&mut state) % 38) as i8) - 18)
            .collect();
        if let Some(last) = digits.last_mut() {
            *last = 1;
        }
        WideBalanced38::try_from_digits(digits).unwrap()
    }

    #[test]
    fn div_adversarial_wide_remainder() {
        let divisor_widths = [1usize, 2, 25, 100, 1024, 2048, 4096];
        let dividend_widths = [1usize, 2, 25, 100, 1024, 2048, 4096, 8192];
        let mut cases = 0u64;

        for &dw in &divisor_widths {
            for &aw in &dividend_widths {
                if aw < dw || aw > MAX_INTERNAL_DIVIDEND_DIGITS {
                    continue;
                }
                for k in 0..8u64 {
                    let divisor =
                        positive_wide(dw, 20261130 + dw as u64 * 100 + k);
                    let dividend =
                        positive_wide(aw, 20261131 + aw as u64 * 100 + k);
                    let got = try_rem_wide(&dividend, &divisor)
                        .expect("wide remainder");
                    let expected = Oracle::rem_euclidean(
                        &Oracle::from_digits(dividend.as_digits()),
                        &Oracle::from_digits(divisor.as_digits()),
                    )
                    .expect("oracle remainder");
                    assert_eq!(
                        Oracle::from_digits(got.as_digits()),
                        expected,
                        "dw={dw} aw={aw} k={k}"
                    );
                    cases += 1;
                }
            }
        }

        let one = positive_wide(1, 2);
        let over_divisor = positive_wide(MAX_OPERAND_DIGITS + 1, 1);
        assert!(matches!(
            try_rem_wide(&one, &over_divisor),
            Err(ArithmeticError::OperandTooLong { digits, limit })
                if digits == MAX_OPERAND_DIGITS + 1
                    && limit == MAX_OPERAND_DIGITS
        ));

        let over_dividend =
            positive_wide(MAX_INTERNAL_DIVIDEND_DIGITS + 1, 3);
        assert!(matches!(
            try_rem_wide(&over_dividend, &one),
            Err(ArithmeticError::OperandTooLong { digits, limit })
                if digits == MAX_INTERNAL_DIVIDEND_DIGITS + 1
                    && limit == MAX_INTERNAL_DIVIDEND_DIGITS
        ));

        assert_eq!(
            try_rem_wide(&one, &WideBalanced38::zero()),
            Err(ArithmeticError::DivisionByZero)
        );

        println!("CASES div_adversarial.wide_remainder = {cases}");
    }
}
