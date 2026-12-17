//! A4 acceptance: algebraic identities, stated precisely and checked
//! structurally (equal canonical digit vectors), not merely by value.

mod support;

use std::cmp::Ordering;

use support::oracle::Oracle;
use support::{random_digits, random_digits_exact, value};
use wide_b38::WideBalanced38;

/// Commutativity: `a·b = b·a` for all a, b.
#[test]
fn multiplication_is_commutative() {
    let mut cases = 0;
    for n in [1usize, 2, 26, 100, 244] {
        for i in 0..5u64 {
            let a = value(&random_digits_exact(n, 10_000 + i + n as u64));
            let b = value(&random_digits_exact(n, 20_000 + i + n as u64));
            assert_eq!(a.try_mul(&b).unwrap(), b.try_mul(&a).unwrap(), "n={n}");
            cases += 1;
        }
    }
    println!("CASES identities.commutativity = {cases}");
}

/// Associativity: `(a·b)·c = a·(b·c)`.
#[test]
fn multiplication_is_associative() {
    let mut cases = 0;
    for n in [3usize, 26, 100] {
        for i in 0..4u64 {
            let a = value(&random_digits_exact(n, 100 + i));
            let b = value(&random_digits_exact(n, 200 + i));
            let c = value(&random_digits_exact(n, 300 + i));
            let left = a.try_mul(&b).unwrap().try_mul(&c).unwrap();
            let right = a.try_mul(&b.try_mul(&c).unwrap()).unwrap();
            assert_eq!(left, right, "n={n} i={i}");
            cases += 1;
        }
    }
    println!("CASES identities.associativity = {cases}");
}

/// Distributivity over addition: `a·(b + c) = a·b + a·c`.
#[test]
fn multiplication_distributes_over_addition() {
    let mut cases = 0;
    for n in [3usize, 26, 100] {
        for i in 0..4u64 {
            let a = value(&random_digits_exact(n, 400 + i));
            let b = value(&random_digits_exact(n, 500 + i));
            let c = value(&random_digits_exact(n, 600 + i));
            let left = a.try_mul(&b.try_add(&c).unwrap()).unwrap();
            let right = a
                .try_mul(&b)
                .unwrap()
                .try_add(&a.try_mul(&c).unwrap())
                .unwrap();
            assert_eq!(left, right, "n={n} i={i}");
            cases += 1;
        }
    }
    println!("CASES identities.distributivity = {cases}");
}

/// Sign laws: `(-a)·b = -(a·b) = a·(-b)` and `(-a)·(-b) = a·b`.
#[test]
fn sign_laws_hold() {
    let mut cases = 0;
    for n in [1usize, 2, 26, 100] {
        for i in 0..3u64 {
            let a = value(&random_digits_exact(n, 700 + i));
            let b = value(&random_digits_exact(n, 800 + i));
            let neg_a = a.try_neg().unwrap();
            let neg_b = b.try_neg().unwrap();
            let direct = a.try_mul(&b).unwrap();
            assert_eq!(neg_a.try_mul(&b).unwrap(), direct.try_neg().unwrap());
            assert_eq!(a.try_mul(&neg_b).unwrap(), direct.try_neg().unwrap());
            assert_eq!(neg_a.try_mul(&neg_b).unwrap(), direct);
            cases += 3;
        }
    }
    println!("CASES identities.sign = {cases}");
}

/// Identities: `a·1 = a`, `a·0 = 0`, `a·(-1) = -a`, and `|a·b| = |a|·|b|`.
#[test]
fn identity_and_absolute_value_laws() {
    let one = WideBalanced38::from_i128(1);
    let neg_one = WideBalanced38::from_i128(-1);
    let mut cases = 0;
    for n in [1usize, 2, 26, 100] {
        let a = value(&random_digits_exact(n, 900 + n as u64));
        let b = value(&random_digits_exact(n, 950 + n as u64));
        assert_eq!(a.try_mul(&one).unwrap(), a);
        assert!(a.try_mul(&WideBalanced38::zero()).unwrap().is_zero());
        assert_eq!(a.try_mul(&neg_one).unwrap(), a.try_neg().unwrap());
        assert_eq!(
            a.try_mul(&b).unwrap().try_abs().unwrap(),
            a.try_abs().unwrap().try_mul(&b.try_abs().unwrap()).unwrap()
        );
        assert_eq!(
            a.try_cmp_abs(&b).unwrap(),
            a.try_abs()
                .unwrap()
                .cmp_signed(&b.try_abs().unwrap())
                .then(Ordering::Equal)
        );
        cases += 5;
    }
    println!("CASES identities.identity_abs = {cases}");
}

/// Structural equality of equal values: `from_digits` canonicalises, so two
/// spellings of the same value must have identical digit vectors.
#[test]
fn canonical_form_makes_equality_structural() {
    assert_eq!(value(&[1, 0, 0]), value(&[1]));
    assert_eq!(value(&[0, 0, 1]), value(&[0, 0, 1]));
    assert_ne!(value(&[0, 0, 1]), value(&[0, 1]));
    let a = value(&random_digits_exact(50, 1234));
    let b = value(&random_digits_exact(50, 5678));
    let p = a.try_mul(&b).unwrap();
    let q = b.try_mul(&a).unwrap();
    assert_eq!(p.as_digits(), q.as_digits());
    println!("CASES identities.canonical_equality = 5");
}

/// Oracle check that multiplication and addition agree on a mixed expression.
#[test]
fn mixed_expression_matches_oracle() {
    let mut cases = 0;
    for n in [5usize, 26, 100] {
        for i in 0..3u64 {
            let a = value(&random_digits(n, 3000 + i));
            let b = value(&random_digits(n, 4000 + i));
            let c = value(&random_digits(n, 5000 + i));
            let native = a
                .try_mul(&b)
                .unwrap()
                .try_add(&c.try_mul(&a).unwrap())
                .unwrap();
            let oa = Oracle::from_digits(a.as_digits());
            let ob = Oracle::from_digits(b.as_digits());
            let oc = Oracle::from_digits(c.as_digits());
            let expected = oa.mul(&ob).add(&oc.mul(&oa));
            assert_eq!(Oracle::from_digits(native.as_digits()), expected);
            cases += 1;
        }
    }
    println!("CASES identities.mixed_oracle = {cases}");
}
