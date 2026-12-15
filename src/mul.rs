//! Native arbitrary-width multiplication.
//!
//! Schoolbook grid on signed membrane digits, carried with Euclidean
//! remainder semantics. The algorithm is the one audited in `balanced38`
//! 1.2.1 (`checked_mul`, `src/balanced.rs` lines 273-335) with three changes:
//! the 25-place cap is removed, the final `i128` shore fold is removed, and
//! the column accumulator is widened from `i32` to `i64`.
//!
//! # Accumulator safety
//!
//! Let `n = min(len(a), len(b))` and recall every digit has magnitude at most
//! 19. A raw column collects at most `n` products of magnitude at most
//! `19·19 = 361`, so `|buf[k]| ≤ 361·n = A`. The carry obeys
//! `|carry| ≤ (A + |carry_prev| + 19)/38`, whose fixed point is
//! `(A + 19)/37`. Hence every value that reaches an `i64` variable satisfies
//!
//! ```text
//! |t| ≤ A + (A + 19)/37 = (38·361·n + 19)/37 ≤ 370.757·n + 0.51
//! ```
//!
//! Solving for `i64::MAX` gives `n ≤ 24_877_151_579_211_744`, the value of
//! [`crate::MAX_SAFE_OPERAND_DIGITS`]. This is a derivation, not a Lean
//! theorem. For comparison, `i32` is safe only up to `n = 5_792_163` and first
//! fails at `n = 5_792_164`, whose column buffer is ~44 MiB — a reachable size.
//! The `i64` limit cannot be reached by any allocation that fits in real memory
//! (it needs ~0.345 EiB of buffer).
//!
//! In normal operation the practical policy in
//! [`crate::MAX_MULTIPLICAND_DIGITS`] refuses wider operands first, before any
//! buffer is allocated.
//!
//! # Complexity
//!
//! `O(la·lb)` time and `O(la + lb)` auxiliary space.

use crate::{
    ArithmeticError, WideBalanced38, MAX_MULTIPLICAND_DIGITS, MAX_SAFE_OPERAND_DIGITS,
};

impl WideBalanced38 {
    /// Exact product, computed entirely on native balanced digits.
    ///
    /// Never converts either operand to `i128` or to any conventional
    /// big-integer type.
    ///
    /// # Errors
    ///
    /// - [`ArithmeticError::OperandTooWide`] if
    ///   `min(len(self), len(other)) > MAX_SAFE_OPERAND_DIGITS`;
    /// - [`ArithmeticError::OperandTooLong`] if either operand is longer than
    ///   [`crate::MAX_MULTIPLICAND_DIGITS`] (the practical policy);
    /// - [`ArithmeticError::AllocationFailed`] if the column buffer or the
    ///   output cannot be allocated. This path is not exercised by the test
    ///   suite: triggering it safely would require a deliberate
    ///   memory-exhaustion attempt.
    pub fn try_mul(&self, other: &Self) -> Result<Self, ArithmeticError> {
        let (la, lb) = (self.digits.len(), other.digits.len());

        // Length-only checks, deliberately before any allocation: a refused
        // multiplication must not create the column buffer at all.
        if let Some(error) = width_refusal(la, lb) {
            return Err(error);
        }

        if self.is_zero() || other.is_zero() {
            return Ok(Self::zero());
        }

        // Fast paths for ±1 and one-digit operands (the existing width
        // checks above are preserved).
        if la == 1 && (self.digits[0] == 1 || self.digits[0] == -1) {
            return if self.digits[0] == 1 {
                Ok(other.clone())
            } else {
                other.try_neg()
            };
        }
        if lb == 1 && (other.digits[0] == 1 || other.digits[0] == -1) {
            return if other.digits[0] == 1 {
                Ok(self.clone())
            } else {
                self.try_neg()
            };
        }
        if la == 1 || lb == 1 {
            let (scalar, long) = if la == 1 {
                (self.digits[0], other)
            } else {
                (other.digits[0], self)
            };
            let mut digits: Vec<i8> = Vec::new();
            digits
                .try_reserve_exact(long.digits.len() + 1)
                .map_err(|_| ArithmeticError::AllocationFailed)?;
            let mut carry: i64 = 0;
            for &d in &long.digits {
                let t = i64::from(d) * i64::from(scalar) + carry;
                let r = t.rem_euclid(38);
                let dd = if r > 19 { r - 38 } else { r };
                digits.push(dd as i8);
                carry = t.div_euclid(38) + i64::from(r > 19);
            }
            while carry != 0 {
                let r = carry.rem_euclid(38);
                let dd = if r > 19 { r - 38 } else { r };
                digits.push(dd as i8);
                carry = carry.div_euclid(38) + i64::from(r > 19);
            }
            return Self::try_from_canonical(digits);
        }

        let n = la.min(lb);
        let total = la.checked_add(lb).ok_or(ArithmeticError::AllocationFailed)?;

        let mut buf: Vec<i64> = Vec::new();
        buf.try_reserve_exact(total)
            .map_err(|_| ArithmeticError::AllocationFailed)?;
        buf.resize(total, 0);

        // Schoolbook grid: row i contributes a_i · b_j to column i+j.
        for (i, &a) in self.digits.iter().enumerate() {
            if a == 0 {
                continue; // a gap contributes nothing
            }
            let av = i64::from(a);
            let row = &mut buf[i..i + lb];
            for (j, &b) in other.digits.iter().enumerate() {
                row[j] += av * i64::from(b);
            }
        }

        let cap = total.checked_add(1).ok_or(ArithmeticError::AllocationFailed)?;
        let mut digits: Vec<i8> = Vec::new();
        digits
            .try_reserve_exact(cap)
            .map_err(|_| ArithmeticError::AllocationFailed)?;

        let mut carry: i64 = 0;
        for &c in &buf {
            let t = c + carry;
            debug_assert!(
                u128::from(t.unsigned_abs()) <= column_bound(n),
                "mul column exceeded the derived i64 bound"
            );
            // Euclidean remainder: correct for negative t. Ordinary `%` is not.
            let r = t.rem_euclid(38);
            let d = if r > 19 { r - 38 } else { r }; // 0..=37 -> -18..=19
            digits.push(d as i8);
            // carry = (t - d)/38, computed as div_euclid + (r > 19) so that the
            // intermediate `t - d` is never formed: at the documented limit it
            // could exceed i64::MAX. From t = 38q + r:
            //   r <= 19  -> d = r      -> carry = q
            //   r >  19  -> d = r - 38 -> carry = q + 1
            carry = t.div_euclid(38) + i64::from(r > 19);
        }
        while carry != 0 {
            let r = carry.rem_euclid(38);
            let d = if r > 19 { r - 38 } else { r };
            digits.push(d as i8);
            carry = carry.div_euclid(38) + i64::from(r > 19);
        }

        Self::try_from_canonical(digits)
    }
}

/// Decide whether the operands may be multiplied, before any allocation.
///
/// The derived accumulator bound is checked first (a correctness guard), then
/// the practical operand-width policy (a resource guard). Both are length-only
/// checks, and both run before `Vec::new` / `try_reserve_exact` in
/// [`WideBalanced38::try_mul`].
fn width_refusal(len_a: usize, len_b: usize) -> Option<ArithmeticError> {
    let n = len_a.min(len_b);
    if n as u64 > MAX_SAFE_OPERAND_DIGITS {
        return Some(ArithmeticError::OperandTooWide {
            min_digits: n,
            limit: MAX_SAFE_OPERAND_DIGITS,
        });
    }
    let longest = len_a.max(len_b);
    if longest > MAX_MULTIPLICAND_DIGITS {
        return Some(ArithmeticError::OperandTooLong {
            digits: longest,
            limit: MAX_MULTIPLICAND_DIGITS,
        });
    }
    None
}

/// `(38·361·n + 19)/37`, the derived bound on `|t|` for `n = min(la, lb)`.
fn column_bound(n: usize) -> u128 {
    (361u128 * 38 * n as u128 + 19) / 37
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_bound_is_the_stated_formula() {
        assert_eq!(column_bound(1), (361 * 38 + 19) / 37);
        assert_eq!(column_bound(811), (361 * 38 * 811 + 19) / 37);
        // The documented limit is the largest n whose worst column still fits.
        let limit = MAX_SAFE_OPERAND_DIGITS as usize;
        assert!(column_bound(limit) <= u128::from(i64::MAX as u64));
        assert!(column_bound(limit + 1) > u128::from(i64::MAX as u64));
        println!(
            "i64 column limit: n = {limit}, bound = {}, headroom = {}",
            column_bound(limit),
            u128::from(i64::MAX as u64) - column_bound(limit)
        );
    }

    #[test]
    fn width_policy_boundaries() {
        assert!(width_refusal(MAX_MULTIPLICAND_DIGITS, 1).is_none());
        assert!(width_refusal(1, MAX_MULTIPLICAND_DIGITS).is_none());

        assert!(matches!(
            width_refusal(MAX_MULTIPLICAND_DIGITS + 1, 1),
            Some(ArithmeticError::OperandTooLong { digits, limit })
                if digits == MAX_MULTIPLICAND_DIGITS + 1
                    && limit == MAX_MULTIPLICAND_DIGITS
        ));
        assert!(matches!(
            width_refusal(1, MAX_MULTIPLICAND_DIGITS + 1),
            Some(ArithmeticError::OperandTooLong { .. })
        ));
        assert!(matches!(
            width_refusal(MAX_MULTIPLICAND_DIGITS + 1, MAX_MULTIPLICAND_DIGITS + 2),
            Some(ArithmeticError::OperandTooLong { digits, .. })
                if digits == MAX_MULTIPLICAND_DIGITS + 2
        ));

        // The derived accumulator guard remains the outer check.
        let huge = MAX_SAFE_OPERAND_DIGITS as usize;
        assert!(matches!(
            width_refusal(huge + 1, huge + 1),
            Some(ArithmeticError::OperandTooWide { .. })
        ));
    }

    #[test]
    fn width_policy_is_length_only_and_allocates_nothing() {
        // `width_refusal` takes lengths, not values. Passing `usize::MAX`
        // would abort immediately if it tried to allocate; it returns at once.
        assert!(width_refusal(usize::MAX, usize::MAX).is_some());
    }
    #[test]
    fn mul_unit_and_single_digit_fast_paths() {
        let one = WideBalanced38::from_i128(1);
        let neg_one = WideBalanced38::from_i128(-1);
        let a = WideBalanced38::from_i128(123_456_789);
        assert_eq!(a.try_mul(&one).unwrap(), a);
        assert_eq!(a.try_mul(&neg_one).unwrap(), a.try_neg().unwrap());
        assert_eq!(one.try_mul(&a).unwrap(), a);
        assert_eq!(neg_one.try_mul(&a).unwrap(), a.try_neg().unwrap());
        for s in -18..=19i128 {
            if s == 0 {
                continue;
            }
            let sv = WideBalanced38::from_i128(s);
            let p = a.try_mul(&sv).unwrap();
            let want = WideBalanced38::from_i128(123_456_789i128 * s);
            assert_eq!(p, want, "s={s}");
            assert_eq!(sv.try_mul(&a).unwrap(), want, "left s={s}");
        }
        let b = WideBalanced38::from_i128(38);
        let s = WideBalanced38::from_i128(19);
        assert_eq!(s.try_mul(&b).unwrap(), b.try_mul(&s).unwrap());
    }

}
