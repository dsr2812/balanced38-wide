//! Signed and absolute comparison.

use core::cmp::Ordering;

use crate::{ArithmeticError, WideBalanced38};

impl WideBalanced38 {
    /// Sign of `self - other`, computed without allocation and without
    /// folding to `i128`.
    ///
    /// Let `k` be the highest place where the two canonical digit strings
    /// differ. The contribution of place `k` is `|a_k - b_k|·38^k ≥ 38^k`,
    /// while every lower place contributes at most
    /// `Σ_{i<k} 37·38^i = 38^k - 1`. The lower places therefore cannot
    /// overturn the sign at place `k`.
    pub fn cmp_signed(&self, other: &Self) -> Ordering {
        let len = self.digits.len().max(other.digits.len());
        for i in (0..len).rev() {
            let a = *self.digits.get(i).unwrap_or(&0);
            let b = *other.digits.get(i).unwrap_or(&0);
            if a != b {
                return a.cmp(&b);
            }
        }
        Ordering::Equal
    }

    /// Compare absolute values.
    ///
    /// Normalises both sides to non-negative values first, because digit
    /// length alone does not order magnitudes across signs: `-19` has two
    /// digits and `19` has one, yet `|-19| = |19|`.
    ///
    /// # Errors
    ///
    /// Returns [`ArithmeticError::AllocationFailed`] if a normalised copy
    /// cannot be allocated.
    pub fn try_cmp_abs(&self, other: &Self) -> Result<Ordering, ArithmeticError> {
        let a = self.try_abs()?;
        let b = other.try_abs()?;
        Ok(a.cmp_signed(&b))
    }
}
