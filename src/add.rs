//! Addition, subtraction and negation on the balanced digit store.
//!
//! All three are total at any width: the column sum of two digits plus a carry
//! lies in `[-37, +39]`, which one compare-and-±38 settles. No division, no
//! modulus, no shore check.

use crate::{ArithmeticError, WideBalanced38, DIGIT_MAX, DIGIT_MIN};

impl WideBalanced38 {
    /// Negation: digit-wise mirror with the debt walked upward.
    ///
    /// The membrane is closed under negation except for `+19`, whose mirror
    /// `-19` is one past the gate; the mirror therefore rebalances to `19`
    /// with a `-38` debt carried to the next place.
    ///
    /// # Errors
    ///
    /// Returns [`ArithmeticError::AllocationFailed`] if the output cannot be
    /// allocated.
    pub fn try_neg(&self) -> Result<Self, ArithmeticError> {
        let cap = self
            .digits
            .len()
            .checked_add(2)
            .ok_or(ArithmeticError::AllocationFailed)?;
        let mut out: Vec<i8> = Vec::new();
        out.try_reserve_exact(cap)
            .map_err(|_| ArithmeticError::AllocationFailed)?;

        let mut carry: i8 = 0;
        for &d in &self.digits {
            let t = -i32::from(d) + i32::from(carry);
            let (digit, next) = if t < i32::from(DIGIT_MIN) {
                (t + 38, -1)
            } else if t > i32::from(DIGIT_MAX) {
                (t - 38, 1)
            } else {
                (t, 0)
            };
            out.push(digit as i8);
            carry = next;
        }
        while carry != 0 {
            let t = i32::from(carry);
            let (digit, next) = if t < i32::from(DIGIT_MIN) {
                (t + 38, -1)
            } else if t > i32::from(DIGIT_MAX) {
                (t - 38, 1)
            } else {
                (t, 0)
            };
            out.push(digit as i8);
            carry = next;
        }
        Self::try_from_canonical(out)
    }

    /// Addition: Avizienis rebalance on the signed digits.
    ///
    /// # Errors
    ///
    /// Returns [`ArithmeticError::AllocationFailed`] if the output cannot be
    /// allocated.
    pub fn try_add(&self, other: &Self) -> Result<Self, ArithmeticError> {
        let len = self.digits.len().max(other.digits.len());
        let cap = len
            .checked_add(2)
            .ok_or(ArithmeticError::AllocationFailed)?;
        let mut out: Vec<i8> = Vec::new();
        out.try_reserve_exact(cap)
            .map_err(|_| ArithmeticError::AllocationFailed)?;

        let mut carry: i8 = 0;
        for i in 0..len {
            let t = i32::from(carry)
                + i32::from(*self.digits.get(i).unwrap_or(&0))
                + i32::from(*other.digits.get(i).unwrap_or(&0));
            let (digit, next) = if t > i32::from(DIGIT_MAX) {
                (t - 38, 1)
            } else if t < i32::from(DIGIT_MIN) {
                (t + 38, -1)
            } else {
                (t, 0)
            };
            debug_assert!(
                (DIGIT_MIN..=DIGIT_MAX).contains(&(digit as i8)),
                "add column left the membrane"
            );
            out.push(digit as i8);
            carry = next;
        }
        while carry != 0 {
            let t = i32::from(carry);
            let (digit, next) = if t > i32::from(DIGIT_MAX) {
                (t - 38, 1)
            } else if t < i32::from(DIGIT_MIN) {
                (t + 38, -1)
            } else {
                (t, 0)
            };
            out.push(digit as i8);
            carry = next;
        }
        Self::try_from_canonical(out)
    }

    /// Subtraction, defined as addition of the negation. Never refuses for
    /// mathematical reasons; the reflected lane holds both shores.
    ///
    /// # Errors
    ///
    /// Returns [`ArithmeticError::AllocationFailed`] if an intermediate
    /// cannot be allocated.
    pub fn try_sub(&self, other: &Self) -> Result<Self, ArithmeticError> {
        self.try_add(&other.try_neg()?)
    }
}
