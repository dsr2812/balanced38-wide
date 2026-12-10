//! Native modular arithmetic on the balanced base-38 lane.
//!
//! Contracts, for `M = |modulus|` and `modulus != 0`:
//!
//! ```text
//! try_rem_euclidean(a, m) -> r        a = m*q + r,       0 <= r < M
//! try_add_mod(a, b, m)    -> r        r = (a + b) mod M, 0 <= r < M
//! try_sub_mod(a, b, m)    -> r        r = (a - b) mod M, 0 <= r < M
//! try_mul_mod(a, b, m)    -> r        r = (a * b) mod M, 0 <= r < M
//! ```
//!
//! Negative moduli are normalised by their absolute value, matching the
//! existing Euclidean division contract. Zero moduli are refused with
//! [`ArithmeticError::DivisionByZero`] before any allocation.
//!
//! Public operands remain bound by [`MAX_OPERAND_DIGITS`]. Modular
//! multiplication's derived product may reach
//! [`crate::div::MAX_INTERNAL_DIVIDEND_DIGITS`] (8192); the private reducer
//! enforces that bound independently and is not public.

use core::cmp::Ordering;

use crate::div::{
    fallible_one, try_dense_digits, try_rem_wide, MAX_INTERNAL_DIVIDEND_DIGITS,
};
use crate::{ArithmeticError, WideBalanced38, MAX_OPERAND_DIGITS};

/// Check all public operand widths before any arithmetic.
fn width_error_mod(
    a: &WideBalanced38,
    b: Option<&WideBalanced38>,
    modulus: &WideBalanced38,
) -> Option<ArithmeticError> {
    let mut longest = a.len().max(modulus.len());
    if let Some(b) = b {
        longest = longest.max(b.len());
    }
    if longest > MAX_OPERAND_DIGITS {
        Some(ArithmeticError::OperandTooLong {
            digits: longest,
            limit: MAX_OPERAND_DIGITS,
        })
    } else {
        None
    }
}

pub(crate) fn is_one(value: &WideBalanced38) -> bool {
    value.len() == 1 && value.as_digits()[0] == 1
}

/// `x^38 mod modulus` via the approved seven-multiplication chain:
/// `38 = 32 + 4 + 2`.
fn pow38_mod(
    x: &WideBalanced38,
    modulus: &WideBalanced38,
) -> Result<WideBalanced38, ArithmeticError> {
    let x2 = x.try_mul_mod(x, modulus)?;
    let x4 = x2.try_mul_mod(&x2, modulus)?;
    let x8 = x4.try_mul_mod(&x4, modulus)?;
    let x16 = x8.try_mul_mod(&x8, modulus)?;
    let x32 = x16.try_mul_mod(&x16, modulus)?;
    let x36 = x32.try_mul_mod(&x4, modulus)?;
    x36.try_mul_mod(&x2, modulus)
}

impl WideBalanced38 {
    /// Euclidean remainder: `self mod modulus`, in `0..|modulus|`.
    ///
    /// This is a thin use of [`Self::try_div_rem_euclidean`]; the division
    /// algorithm is not duplicated. Negative dividends return a nonnegative
    /// remainder, and a negative modulus is handled by its absolute value.
    ///
    /// # Errors
    ///
    /// [`ArithmeticError::DivisionByZero`] for a zero modulus,
    /// [`ArithmeticError::OperandTooLong`] beyond the public operand policy,
    /// or [`ArithmeticError::AllocationFailed`].
    pub fn try_rem_euclidean(
        &self,
        modulus: &Self,
    ) -> Result<Self, ArithmeticError> {
        let (_, remainder) = self.try_div_rem_euclidean(modulus)?;
        Ok(remainder)
    }

    /// Modular addition: `(self + other) mod |modulus|`.
    ///
    /// Operands are reduced first; the reduced sum is `< 2M`, so at most one
    /// conditional subtraction of `M` is required.
    ///
    /// # Errors
    ///
    /// Zero modulus, an over-policy public operand, or allocation failure.
    pub fn try_add_mod(
        &self,
        other: &Self,
        modulus: &Self,
    ) -> Result<Self, ArithmeticError> {
        if modulus.is_zero() {
            return Err(ArithmeticError::DivisionByZero);
        }
        if let Some(error) = width_error_mod(self, Some(other), modulus) {
            return Err(error);
        }
        let modulus_abs = modulus.try_abs()?;
        if is_one(&modulus_abs) {
            return Ok(Self::zero());
        }

        let a = self.try_rem_euclidean(&modulus_abs)?;
        let b = other.try_rem_euclidean(&modulus_abs)?;
        let sum = a.try_add(&b)?;
        if sum.cmp_signed(&modulus_abs) == Ordering::Less {
            Ok(sum)
        } else {
            sum.try_sub(&modulus_abs)
        }
    }

    /// Modular subtraction: `(self - other) mod |modulus|`.
    ///
    /// Operands are reduced first; the difference lies in `(-M, M)`, so at
    /// most one conditional addition of `M` is required.
    ///
    /// # Errors
    ///
    /// Zero modulus, an over-policy public operand, or allocation failure.
    pub fn try_sub_mod(
        &self,
        other: &Self,
        modulus: &Self,
    ) -> Result<Self, ArithmeticError> {
        if modulus.is_zero() {
            return Err(ArithmeticError::DivisionByZero);
        }
        if let Some(error) = width_error_mod(self, Some(other), modulus) {
            return Err(error);
        }
        let modulus_abs = modulus.try_abs()?;
        if is_one(&modulus_abs) {
            return Ok(Self::zero());
        }

        let a = self.try_rem_euclidean(&modulus_abs)?;
        let b = other.try_rem_euclidean(&modulus_abs)?;
        let difference = a.try_sub(&b)?;
        if difference.is_negative() {
            difference.try_add(&modulus_abs)
        } else {
            Ok(difference)
        }
    }

    /// Modular multiplication: `(self * other) mod |modulus|`.
    ///
    /// Both operands are reduced first, then multiplied with the existing
    /// native schoolbook multiplication. The derived product (at most
    /// `2 * MAX_OPERAND_DIGITS` digits) is reduced through the crate-private
    /// wide-dividend entry point, which reuses the audited dense division.
    /// The public 4096-digit operand policy is unchanged.
    ///
    /// # Errors
    ///
    /// Zero modulus, an over-policy public operand, a derived product beyond
    /// the internal 8192-digit allowance (unreachable for valid public
    /// operands), or allocation failure.
    pub fn try_mul_mod(
        &self,
        other: &Self,
        modulus: &Self,
    ) -> Result<Self, ArithmeticError> {
        if modulus.is_zero() {
            return Err(ArithmeticError::DivisionByZero);
        }
        if let Some(error) = width_error_mod(self, Some(other), modulus) {
            return Err(error);
        }
        let modulus_abs = modulus.try_abs()?;
        if is_one(&modulus_abs) {
            return Ok(Self::zero());
        }

        let a = self.try_rem_euclidean(&modulus_abs)?;
        let b = other.try_rem_euclidean(&modulus_abs)?;
        if a.is_zero() || b.is_zero() {
            return Ok(Self::zero());
        }

        let product = a.try_mul(&b)?;
        // Explicit caller-side guard; the private reducer enforces the same
        // bound independently.
        if product.len() > MAX_INTERNAL_DIVIDEND_DIGITS {
            return Err(ArithmeticError::OperandTooLong {
                digits: product.len(),
                limit: MAX_INTERNAL_DIVIDEND_DIGITS,
            });
        }
        try_rem_wide(&product, &modulus_abs)
    }

    /// Modular exponentiation: `self^exponent mod |modulus|`.
    ///
    /// The exponent must be nonnegative. `0^0` is the empty product
    /// `1 mod M` (`1` for `M > 1`, `0` for `M = 1`). A negative exponent
    /// returns [`ArithmeticError::NegativeExponent`]; modular inverses are
    /// not implemented. Negative bases are reduced modulo `M`, and negative
    /// moduli are normalised by their absolute value.
    ///
    /// # Algorithm
    ///
    /// Radix-38 left-to-right exponentiation. Let `P` be the value of the
    /// exponent digits already processed. The invariant is
    /// `result ≡ base^P (mod M)` with `0 <= result < M`. Initialising from
    /// the highest dense digit satisfies it with `P = d_top`. For each next
    /// digit `d`, `P' = 38P + d`; the seven-multiplication chain computes
    /// `result^38 ≡ base^(38P)`, and multiplying by `T[d] = base^d` gives
    /// `base^(38P+d)`. Every modular operation returns a canonical residue,
    /// so the invariant and the range are preserved. At termination `P = e`.
    ///
    /// This is a mathematical derivation, not a machine-checked proof.
    ///
    /// # Cost
    ///
    /// Up to `36 + 8(D-1)` modular multiplications for `D` dense exponent
    /// digits, plus a table of at most 37 values. Each modular multiplication
    /// currently uses schoolbook multiplication and restoring division, so
    /// large exponent/modulus combinations are computationally expensive.
    /// No timing or speed advantage is claimed.
    ///
    /// # Errors
    ///
    /// [`ArithmeticError::DivisionByZero`] for a zero modulus,
    /// [`ArithmeticError::NegativeExponent`] for a negative exponent,
    /// [`ArithmeticError::OperandTooLong`] beyond the public 4096-digit
    /// operand policy, or [`ArithmeticError::AllocationFailed`].
    pub fn try_pow_mod(
        &self,
        exponent: &Self,
        modulus: &Self,
    ) -> Result<Self, ArithmeticError> {
        // 1. Zero modulus: no allocation.
        if modulus.is_zero() {
            return Err(ArithmeticError::DivisionByZero);
        }
        // 2. Public operand widths.
        if let Some(error) = width_error_mod(self, Some(exponent), modulus) {
            return Err(error);
        }
        // 3. Negative exponent.
        if exponent.is_negative() {
            return Err(ArithmeticError::NegativeExponent);
        }
        // 4. Normalise the modulus.
        let modulus_abs = modulus.try_abs()?;
        // 5. Modulus one.
        if is_one(&modulus_abs) {
            return Ok(Self::zero());
        }
        // 6. Zero exponent: empty product.
        if exponent.is_zero() {
            return fallible_one();
        }
        // 7. Reduce the base.
        let base = self.try_rem_euclidean(&modulus_abs)?;

        // 8. Dense exponent digits, most significant last.
        let digits = try_dense_digits(exponent)?;
        if digits.is_empty() {
            return fallible_one();
        }
        let max_digit = *digits.iter().max().expect("digits are nonempty");
        if max_digit == 0 {
            // Defensive: a canonical nonzero exponent cannot reach this.
            return fallible_one();
        }

        // T[d-1] = base^d mod M for d = 1..=max_digit.
        let mut table: Vec<WideBalanced38> = Vec::new();
        table
            .try_reserve_exact(max_digit as usize)
            .map_err(|_| ArithmeticError::AllocationFailed)?;
        table.push(base.try_abs()?);
        for _ in 2..=max_digit {
            let next = table
                .last()
                .expect("table is nonempty")
                .try_mul_mod(&base, &modulus_abs)?;
            table.push(next);
        }

        // Initialise from the most significant digit.
        let mut remaining = digits.iter().rev();
        let first = *remaining.next().expect("digits are nonempty");
        debug_assert!(first >= 1 && first <= max_digit);
        let mut result = table[(first - 1) as usize].try_abs()?;

        // Process the remaining digits.
        for &digit in remaining {
            result = pow38_mod(&result, &modulus_abs)?;
            if digit != 0 {
                result = result.try_mul_mod(
                    &table[(digit - 1) as usize],
                    &modulus_abs,
                )?;
            }
        }
        Ok(result)
    }
}
