//! A4 acceptance: the harness must be able to fail.
//!
//! A differential suite is vacuous if it cannot detect a wrong answer. These
//! tests feed deliberately incorrect results to the *same* comparison function
//! used by the real tests and assert that it rejects them. The tampered values
//! are constructed here, in the test crate only; nothing incorrect ever enters
//! the production lane.

mod support;

use support::{
    all, check_div_rem, check_div_rem_digits, check_mul, check_mul_raw, pow2,
    random_digits_exact, value,
};
use wide_b38::WideBalanced38;

#[test]
fn harness_detects_a_tampered_product_value() {
    let a = value(&all(26, 19));
    let b = value(&all(26, 19));

    // The honest product passes.
    check_mul(&a, &b).expect("the untampered product must pass");

    // The same product with +1 must be rejected.
    let good = a.try_mul(&b).unwrap();
    let wrong = good
        .try_add(&WideBalanced38::from_i128(1))
        .unwrap();
    let error = check_mul_raw(&a, &b, wrong.as_digits())
        .expect_err("a product differing by +1 must be rejected");
    assert!(error.contains("value mismatch"), "{error}");

    println!("negative control (value) rejected: {error}");
}

#[test]
fn harness_detects_a_non_canonical_output() {
    let a = value(&all(26, 19));
    let b = value(&all(26, 19));
    let good = a.try_mul(&b).unwrap();

    // Appending a trailing zero preserves the mathematical value but breaks
    // the canonical form; the string check must reject it before any value
    // comparison can accidentally pass.
    let mut raw = good.as_digits().to_vec();
    raw.push(0);
    let error = check_mul_raw(&a, &b, &raw).expect_err("a trailing gap must be rejected");
    assert!(error.contains("non-canonical"), "{error}");

    println!("negative control (canonicality) rejected: {error}");
}

#[test]
fn harness_accepts_the_control_and_rejects_the_variant() {
    let a = value(&all(100, 19));
    let b = value(&all(100, 19));
    check_mul(&a, &b).expect("control case must pass");

    // Toggle one interior digit: still canonical, but the wrong value.
    let good = a.try_mul(&b).unwrap();
    let mut raw = good.as_digits().to_vec();
    let idx = raw.len() / 2;
    raw[idx] = if raw[idx] >= 19 { raw[idx] - 1 } else { raw[idx] + 1 };
    assert!(support::canonical_ok(&raw));

    let error = check_mul_raw(&a, &b, &raw).expect_err("a flipped digit must be rejected");
    assert!(error.contains("value mismatch"), "{error}");

    println!("negative control (single digit) rejected: {error}");
}

#[test]
fn division_harness_detects_a_tampered_quotient() {
    let a = pow2(4253);
    let b = pow2(1279);
    let (q, r) = a.try_div_rem_euclidean(&b).unwrap();
    check_div_rem(&a, &b).expect("the untampered division must pass");

    let wrong_q = q.try_add(&WideBalanced38::from_i128(1)).unwrap();
    let error = check_div_rem_digits(&a, &b, wrong_q.as_digits(), r.as_digits())
        .expect_err("a quotient differing by +1 must be rejected");
    assert!(error.contains("quotient mismatch"), "{error}");
}

#[test]
fn division_harness_detects_a_tampered_remainder() {
    let a = value(&random_digits_exact(100, 311));
    let b = value(&random_digits_exact(37, 312));
    let (q, r) = a.try_div_rem_euclidean(&b).unwrap();
    check_div_rem(&a, &b).expect("the untampered division must pass");

    let wrong_r = r.try_add(&WideBalanced38::from_i128(1)).unwrap();
    let error = check_div_rem_digits(&a, &b, q.as_digits(), wrong_r.as_digits())
        .expect_err("a remainder differing by +1 must be rejected");
    assert!(
        error.contains("remainder mismatch") || error.contains("remainder is not less"),
        "{error}"
    );
}

#[test]
fn division_harness_detects_a_non_canonical_output() {
    let a = value(&random_digits_exact(100, 411));
    let b = value(&random_digits_exact(37, 412));
    let (q, r) = a.try_div_rem_euclidean(&b).unwrap();
    let mut raw_q = q.as_digits().to_vec();
    raw_q.push(0); // same value, non-canonical

    let error = check_div_rem_digits(&a, &b, &raw_q, r.as_digits())
        .expect_err("a trailing quotient gap must be rejected");
    assert!(error.contains("non-canonical quotient"), "{error}");
}
