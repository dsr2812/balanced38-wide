//! A5.1: practical multiplication width policy.
//!
//! These tests exercise the *policy* boundary, not the derived `i64`
//! accumulator bound. The policy refuses an over-wide operand before the
//! column buffer is created; no test attempts a large allocation.

mod support;

use support::{all, value};
use wide_b38::{ArithmeticError, WideBalanced38, MAX_MULTIPLICAND_DIGITS};

#[test]
fn operand_exactly_at_the_limit_is_accepted() {
    let a = value(&all(MAX_MULTIPLICAND_DIGITS, 19));
    let one = WideBalanced38::from_i128(1);

    let product = a.try_mul(&one).expect("4096 digits must be accepted");
    assert_eq!(product, a);

    let reflected = one.try_mul(&a).expect("4096 digits must be accepted");
    assert_eq!(reflected, a);

    println!("accepted operand length = {MAX_MULTIPLICAND_DIGITS}");
}

#[test]
fn one_digit_beyond_the_limit_is_refused_in_either_order() {
    let a = value(&all(MAX_MULTIPLICAND_DIGITS + 1, 19));
    let one = WideBalanced38::from_i128(1);

    for (label, result) in [("a*1", a.try_mul(&one)), ("1*a", one.try_mul(&a))] {
        match result {
            Err(ArithmeticError::OperandTooLong { digits, limit }) => {
                assert_eq!(digits, MAX_MULTIPLICAND_DIGITS + 1, "{label}");
                assert_eq!(limit, MAX_MULTIPLICAND_DIGITS, "{label}");
            }
            other => panic!("{label}: expected OperandTooLong, got {other:?}"),
        }
    }
}

#[test]
fn both_operands_beyond_the_limit_are_refused() {
    let a = value(&all(MAX_MULTIPLICAND_DIGITS + 1, 19));
    let b = value(&all(MAX_MULTIPLICAND_DIGITS + 2, -18));

    match a.try_mul(&b) {
        Err(ArithmeticError::OperandTooLong { digits, limit }) => {
            assert_eq!(digits, MAX_MULTIPLICAND_DIGITS + 2);
            assert_eq!(limit, MAX_MULTIPLICAND_DIGITS);
        }
        other => panic!("expected OperandTooLong, got {other:?}"),
    }
}

/// The policy is unconditional: an over-wide operand is refused even when the
/// other operand is zero. The refusal happens in the length-only gate at the
/// top of `try_mul`, before any buffer exists.
#[test]
fn the_limit_applies_unconditionally() {
    let a = value(&all(MAX_MULTIPLICAND_DIGITS + 1, 19));
    let zero = WideBalanced38::zero();

    for (label, result) in [("zero*a", zero.try_mul(&a)), ("a*zero", a.try_mul(&zero))] {
        match result {
            Err(ArithmeticError::OperandTooLong { .. }) => {}
            other => panic!("{label}: expected OperandTooLong, got {other:?}"),
        }
    }
}
