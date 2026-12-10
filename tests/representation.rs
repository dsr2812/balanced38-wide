//! A1 acceptance: representation, canonical form, boundaries, ordering.

mod support;

use std::cmp::Ordering;

use support::{all, canonical_ok, random_digits_exact, value};
use wide_b38::{ArithmeticError, WideBalanced38};

#[test]
fn zero_is_the_empty_vector() {
    let z = WideBalanced38::zero();
    assert!(z.is_zero());
    assert!(z.is_empty());
    assert_eq!(z.len(), 0);
    assert_eq!(z.signum(), 0);
    assert_eq!(value(&[]), z);
    assert_eq!(value(&[0]), z);
    assert!(canonical_ok(z.as_digits()));
    println!("CASES representation.zero = 7");
}

#[test]
fn canonicalisation_trims_only_trailing_gaps() {
    assert_eq!(value(&[5, 0, 0]).as_digits(), &[5]);
    assert_eq!(value(&[0, 0, 1]).as_digits(), &[0, 0, 1]);
    assert_eq!(value(&[0, 0, 0]).as_digits(), &[] as &[i8]);
    assert_eq!(value(&[0, 0, 1]).checked_to_i128(), Some(38 * 38));
    println!("CASES representation.canonicalisation = 4");
}

#[test]
fn invalid_digits_are_rejected() {
    let mut rejected = 0;
    for d in [-19i8, 20, i8::MIN, i8::MAX] {
        match WideBalanced38::try_from_digits(vec![d]) {
            Err(ArithmeticError::DigitOutOfRange { digit, .. }) => {
                assert_eq!(digit, d);
                rejected += 1;
            }
            Err(other) => panic!("unexpected error {other}"),
            Ok(v) => panic!("accepted invalid digit {d} as {v:?}"),
        }
    }
    assert!(WideBalanced38::try_from_digits(vec![0, 1, 20]).is_err());
    println!("CASES representation.invalid_rejected = {rejected}");
}

#[test]
fn boundary_digits_and_place_values() {
    assert_eq!(WideBalanced38::from_i128(19).as_digits(), &[19]);
    assert_eq!(WideBalanced38::from_i128(-18).as_digits(), &[-18]);
    assert_eq!(WideBalanced38::from_i128(20).as_digits(), &[-18, 1]);
    assert_eq!(WideBalanced38::from_i128(38).as_digits(), &[0, 1]);
    assert_eq!(WideBalanced38::from_i128(1444).as_digits(), &[0, 0, 1]);
    assert_eq!(WideBalanced38::from_i128(-19).as_digits(), &[19, -1]);
    assert_eq!(WideBalanced38::from_i128(-38).as_digits(), &[0, -1]);
    println!("CASES representation.boundary_digits = 7");
}

#[test]
fn i128_round_trip_and_refusal() {
    let samples = [
        0i128,
        1,
        -1,
        18,
        -18,
        19,
        -19,
        20,
        -20,
        37,
        38,
        -38,
        1444,
        i128::MAX,
        i128::MIN,
    ];
    for &v in &samples {
        let w = WideBalanced38::from_i128(v);
        assert!(canonical_ok(w.as_digits()), "non-canonical form at {v}");
        assert_eq!(w.checked_to_i128(), Some(v), "round trip failed at {v}");
    }

    // 25 all-max digits and any 26-digit value are past the i128 shore.
    assert_eq!(value(&all(25, 19)).checked_to_i128(), None);
    assert_eq!(value(&all(26, 19)).checked_to_i128(), None);

    // The minimum-magnitude 25-digit value does fit.
    let mut d = all(24, 19);
    d.push(1);
    assert!(value(&d).checked_to_i128().is_some());

    println!(
        "CASES representation.i128_round_trip = {}",
        samples.len() + 3
    );
}

#[test]
fn ordering_matches_i128() {
    let mut cases = 0;
    for a in -200i128..=200 {
        for b in -200i128..=200 {
            let x = WideBalanced38::from_i128(a);
            let y = WideBalanced38::from_i128(b);
            assert_eq!(x.cmp_signed(&y), a.cmp(&b), "cmp_signed at ({a}, {b})");
            assert_eq!(x.cmp(&y), a.cmp(&b), "Ord at ({a}, {b})");
            cases += 1;
        }
    }
    println!("CASES representation.ordering = {cases}");
}

#[test]
fn ordering_beyond_the_shore_and_abs_comparison() {
    let big = value(&all(300, 19));
    assert!(big > WideBalanced38::zero());
    let neg = big.try_neg().unwrap();
    assert!(neg < WideBalanced38::zero());
    assert!(neg < big);
    assert_eq!(big.cmp_signed(&big.clone()), Ordering::Equal);

    // -19 has two digits, 19 has one, yet their magnitudes are equal.
    let m = WideBalanced38::from_i128(-19);
    let p = WideBalanced38::from_i128(19);
    assert_eq!((m.len(), p.len()), (2, 1));
    assert_eq!(m.try_cmp_abs(&p).unwrap(), Ordering::Equal);
    assert_eq!(m.cmp_signed(&p), Ordering::Less);
    println!("CASES representation.ordering_beyond_shore = 7");
}

#[test]
fn double_negation_is_the_identity() {
    let mut cases = 0;
    for a in -1000i128..=1000 {
        let x = WideBalanced38::from_i128(a);
        assert_eq!(x.try_neg().unwrap().try_neg().unwrap(), x, "at {a}");
        cases += 1;
    }
    let wide = value(&random_digits_exact(300, 77));
    assert_eq!(wide.try_neg().unwrap().try_neg().unwrap(), wide);
    cases += 1;
    println!("CASES representation.double_negation = {cases}");
}
