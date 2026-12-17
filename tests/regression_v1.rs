//! A5 acceptance: comparison against the unmodified `balanced38` 1.2.1.
//!
//! The published crate is used here as a **fixed-width comparator**, never as
//! the authority for wide results. It is a dev-dependency only; the production
//! lane has no dependency on it.
//!
//! Reconstructing a v1 value from balanced digits goes through the documented
//! digit-level mirror: `dense_digit(d)` maps `[-18, 19]` to `[0, 37]` and
//! `Balanced38::from_dense_digits` maps it back place-for-place. This is the
//! only public way to build a v1 value wider than `from_i128` allows.

mod support;

use balanced38::{dense_digit, Balanced38};
use support::oracle::Oracle;
use support::{all, random_digits_exact, value};
use wide_b38::WideBalanced38;

fn v1_from_digits(digits: &[i8]) -> Balanced38 {
    let dense: Vec<u8> = digits.iter().map(|&d| dense_digit(d)).collect();
    Balanced38::from_dense_digits(&dense)
}

/// Where both lanes are defined, they must agree digit for digit.
#[test]
fn agreement_where_both_lanes_are_defined() {
    let mut cases = 0;

    // 24 max digits times 1..4: the product stays inside i128.
    let a = value(&all(24, 19));
    let v1a = v1_from_digits(a.as_digits());
    for k in 1i128..=4 {
        let b = WideBalanced38::from_i128(k);
        let wide = a.try_mul(&b).unwrap();
        let v1 = v1a
            .checked_mul(&v1_from_digits(b.as_digits()))
            .unwrap_or_else(|| panic!("v1 must handle 24 digits times {k}"));
        assert_eq!(wide.as_digits(), v1.as_digits(), "24 max * {k}");
        cases += 1;
    }

    // 12-digit random pairs: products are ~2.2e37, inside the shore.
    for i in 0..200u64 {
        let a = value(&random_digits_exact(12, 5000 + i));
        let b = value(&random_digits_exact(12, 9000 + i));
        let wide = a.try_mul(&b).unwrap();
        let v1 = v1_from_digits(a.as_digits())
            .checked_mul(&v1_from_digits(b.as_digits()))
            .expect("12-digit products are in shore");
        assert_eq!(wide.as_digits(), v1.as_digits(), "12-digit case {i}");
        cases += 1;
    }

    println!("CASES a5.agreement = {cases}");
}

/// The smallest-magnitude 25-digit value (top place `1`, lower places `-18`)
/// is an operand the old lane can multiply while staying in shore, up to ×4.
#[test]
fn minimal_25_digit_regression() {
    let mut digits = all(24, -18);
    digits.push(1);
    let a = value(&digits);
    assert_eq!(a.len(), 25);
    assert!(a.checked_to_i128().is_some(), "must be in the i128 shore");
    let v1a = v1_from_digits(a.as_digits());

    for k in 1i128..=4 {
        let b = WideBalanced38::from_i128(k);
        let wide = a.try_mul(&b).unwrap();
        let v1 = v1a
            .checked_mul(&v1_from_digits(b.as_digits()))
            .unwrap_or_else(|| panic!("smallest 25-digit value times {k} should be in shore"));
        assert_eq!(wide.as_digits(), v1.as_digits(), "smallest 25 * {k}");
    }
    println!("CASES a5.minimal_25 = 4");
}

/// Two distinct old limits, demonstrated separately:
///
/// 1. the 25-place operand cap (`la > 25`);
/// 2. the i128 product shore (operand allowed, product refused).
#[test]
fn old_limits_and_new_reach() {
    let one = Balanced38::from_i128(1);
    let wide_one = WideBalanced38::from_i128(1);

    // (1) 26 places: the operand cap refuses before any arithmetic.
    let a26 = value(&all(26, 19));
    let v1a = v1_from_digits(a26.as_digits());
    assert_eq!(v1a.as_digits().len(), 26);
    assert_eq!(
        v1a.checked_mul(&one),
        None,
        "old 25-place cap must refuse a 26-place operand"
    );
    assert_eq!(
        a26.try_mul(&wide_one).unwrap(),
        a26,
        "wide lane must handle 26 places"
    );

    // (2a) 25 all-max places: the value itself is past the i128 shore.
    let a25 = value(&all(25, 19));
    let v1b = v1_from_digits(a25.as_digits());
    assert_eq!(v1b.as_digits().len(), 25);
    assert_eq!(v1b.checked_to_i128(), None, "25 all-max is past i128");
    assert_eq!(
        v1b.checked_mul(&one),
        None,
        "old shore must refuse the product"
    );
    assert_eq!(a25.try_mul(&wide_one).unwrap(), a25);

    // (2b) 24 all-max digits times 5: operand cap allows it, product leaves
    // the shore. This separates the two refusals.
    let a24 = value(&all(24, 19));
    let v1c = v1_from_digits(a24.as_digits());
    let five = WideBalanced38::from_i128(5);
    assert_eq!(v1c.as_digits().len(), 24);
    assert_eq!(
        v1c.checked_mul(&Balanced38::from_i128(5)),
        None,
        "24 max * 5 leaves the i128 shore"
    );
    let wide = a24.try_mul(&five).unwrap();
    assert_eq!(wide.len(), 25);
    assert_eq!(
        Oracle::from_digits(wide.as_digits()),
        Oracle::from_digits(a24.as_digits()).mul(&Oracle::from_digits(five.as_digits()))
    );

    println!("CASES a5.old_limits = 6");
}

/// The old crate's own documented reach, restated from measured behaviour.
#[test]
fn three_lane_reach_is_reported_from_behaviour() {
    let a = value(&all(24, 19));
    let v1a = v1_from_digits(a.as_digits());
    assert_eq!(v1a.checked_to_i128().map(|_| ()), Some(()), "24 max fits i128");
    assert_eq!(value(&all(25, 19)).checked_to_i128(), None);

    // BigUint lane has no fixed width: 2^8506 is fine.
    let oracle_wide = Oracle::pow2(8506);
    assert!(oracle_wide.mag.to_string().len() > 1000);

    // Native lane reaches the same value.
    let square = support::pow2(4253).try_mul(&support::pow2(4253)).unwrap();
    assert_eq!(Oracle::from_digits(square.as_digits()), oracle_wide);

    println!(
        "lane reach: i128 <= 25 canonical digits (value-bound); \
         balanced38 1.2.1: <= 25-place operands AND in-shore product; \
         wide_b38: 2^8506 = {} digits; BigUint: {} decimal digits",
        square.len(),
        oracle_wide.mag.to_string().len()
    );
}
