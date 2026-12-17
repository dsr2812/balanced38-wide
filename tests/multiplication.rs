//! A2/A3 acceptance: native multiplication against the independent oracle.

mod support;

use support::oracle::{minimal_positive_digit_count, Oracle};
use support::{all, alternating, canonical_ok, check_mul, pow2, sparse, value};
use wide_b38::WideBalanced38;

/// Exhaustive single-digit products over the whole alphabet, checked in i128
/// (exact at this size, used here only as a test assertion, never as an
/// arithmetic mechanism).
#[test]
fn single_digit_table_is_exact() {
    let mut cases = 0;
    for a in -18i128..=19 {
        for b in -18i128..=19 {
            let x = WideBalanced38::from_i128(a);
            let y = WideBalanced38::from_i128(b);
            let p = x.try_mul(&y).unwrap();
            assert_eq!(p.checked_to_i128(), Some(a * b), "{a} * {b}");
            cases += 1;
        }
    }
    println!("CASES mul.single_digit = {cases}");
}

#[test]
fn width_matrix_matches_oracle() {
    let one = WideBalanced38::from_i128(1);
    let neg_one = WideBalanced38::from_i128(-1);
    let mut cases = 0;

    for &n in &[1usize, 2, 24, 25, 26, 100, 244, 420, 811] {
        let max = value(&all(n, 19));
        let min = value(&all(n, -18));
        let alt = value(&alternating(n));
        let sp = value(&sparse(n));

        let pairs: [(&str, &WideBalanced38, &WideBalanced38); 7] = [
            ("max*max", &max, &max),
            ("max*min", &max, &min),
            ("min*min", &min, &min),
            ("max*alt", &max, &alt),
            ("sparse*max", &sp, &max),
            ("max*1", &max, &one),
            ("max*(-1)", &max, &neg_one),
        ];
        for (name, a, b) in pairs {
            check_mul(a, b).unwrap_or_else(|e| panic!("n={n} {name}: {e}"));
            cases += 1;
        }

        check_mul(&WideBalanced38::zero(), &max).unwrap();
        check_mul(&max, &WideBalanced38::zero()).unwrap();
        cases += 2;
    }
    println!("CASES mul.width_matrix = {cases}");
}

#[test]
fn multiplication_beyond_twenty_five_digits() {
    for n in [26usize, 27, 100] {
        let a = value(&all(n, 19));
        let b = value(&all(n, 19));
        check_mul(&a, &b).unwrap_or_else(|e| panic!("n={n}: {e}"));
        let p = a.try_mul(&b).unwrap();
        assert!(p.len() > 25, "product length {} at n={n}", p.len());
        println!("n={n}: product has {} digits", p.len());
    }
}

#[test]
fn unequal_width_products_are_powers_of_two() {
    let plan: [(usize, usize, usize); 4] = [
        (1279, 1279, 2558),
        (2203, 2203, 4406),
        (1279, 2203, 3482),
        (2203, 4253, 6456),
    ];
    for (p, q, expected_exp) in plan {
        let a = pow2(p);
        let b = pow2(q);
        let product = a.try_mul(&b).unwrap();
        let expected = Oracle::pow2(expected_exp);
        assert_eq!(
            Oracle::from_digits(product.as_digits()),
            expected,
            "2^{p} * 2^{q}"
        );
        let minimal = minimal_positive_digit_count(&expected.mag);
        assert_eq!(
            product.len(),
            minimal,
            "canonical digit count of 2^{expected_exp}"
        );
        println!(
            "2^{p} ({}) * 2^{q} ({}) = 2^{expected_exp} ({} digits)",
            a.len(),
            b.len(),
            product.len()
        );
    }
}

/// The headline reach test: 2^4253 is far beyond `i128` and beyond the old
/// 25-digit cap. Both the operand and the product are verified against the
/// independent oracle, and the digit counts are derived independently rather
/// than taken from the design report.
#[test]
fn two_to_4253_squared_equals_two_to_8506() {
    let start = std::time::Instant::now();

    let a = pow2(4253);
    let a_expected = Oracle::pow2(4253);
    assert_eq!(
        Oracle::from_digits(a.as_digits()),
        a_expected,
        "2^4253 value mismatch"
    );
    let a_min = minimal_positive_digit_count(&a_expected.mag);
    assert_eq!(a.len(), a_min, "2^4253 canonical digit count");
    assert_eq!(a.len(), 811, "2^4253 is 811 canonical digits");

    let product = a.try_mul(&a).unwrap();
    let expected = Oracle::pow2(8506);
    assert_eq!(
        Oracle::from_digits(product.as_digits()),
        expected,
        "2^8506 value mismatch"
    );
    let p_min = minimal_positive_digit_count(&expected.mag);
    assert_eq!(product.len(), p_min, "2^8506 canonical digit count");

    // The output must be canonical and no longer than la + lb.
    assert!(support::canonical_ok(product.as_digits()));
    assert!(product.len() <= a.len() + a.len());

    println!(
        "2^4253: {} digits; 2^8506: {} digits (oracle minimum {}); elapsed = {:?}",
        a.len(),
        product.len(),
        p_min,
        start.elapsed()
    );
}

#[test]
fn zero_one_and_minus_one_at_large_width() {
    let a = value(&all(811, 19));
    let one = WideBalanced38::from_i128(1);
    let neg_one = WideBalanced38::from_i128(-1);

    assert!(a.try_mul(&WideBalanced38::zero()).unwrap().is_zero());
    assert!(WideBalanced38::zero().try_mul(&a).unwrap().is_zero());
    assert_eq!(a.try_mul(&one).unwrap(), a);
    assert_eq!(one.try_mul(&a).unwrap(), a);
    assert_eq!(a.try_mul(&neg_one).unwrap(), a.try_neg().unwrap());
    check_mul(&a, &one).unwrap();
    check_mul(&a, &neg_one).unwrap();
    println!("CASES mul.identity_large = 6");
}

/// L7: an explicit native multiplication whose canonical result contains
/// interior zeros. `38 × 38 = 1444 = [0, 0, 1]`.
#[test]
fn thirty_eight_squared_is_1444_with_interior_zeros() {
    let a = WideBalanced38::from_i128(38);
    let b = WideBalanced38::from_i128(38);

    let product = a.try_mul(&b).expect("38 * 38 must succeed");
    assert_eq!(product.as_digits(), &[0i8, 0, 1]);
    assert!(canonical_ok(product.as_digits()));
    assert_eq!(product.checked_to_i128(), Some(1444));

    check_mul(&a, &b).expect("oracle agreement for 38 * 38");
    assert_eq!(
        Oracle::from_digits(product.as_digits()),
        Oracle::from_digits(&[0i8, 0, 1])
    );

    println!("38 * 38 = 1444 = {:?}", product.as_digits());
}
