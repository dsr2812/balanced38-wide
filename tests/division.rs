//! A7.1 acceptance: native Euclidean division, independently oracle-checked.
//!
//! Every case goes through `support::check_div_rem`, which compares against
//! BigInt Euclidean division, reconstructs `a = b*q + r`, checks
//! `0 <= r < |b|`, and verifies canonicality of both outputs.

mod support;

use support::{check_div_rem, check_div_rem_digits, pow2, random_digits_exact, value};
use wide_b38::{ArithmeticError, WideBalanced38, MAX_OPERAND_DIGITS};

/// Small exact helper: compare against Rust's truncating division adjusted to
/// Euclidean. Used only where the expected values fit in i128.
fn div_case(a: i128, b: i128) {
    let aa = WideBalanced38::from_i128(a);
    let bb = WideBalanced38::from_i128(b);
    check_div_rem(&aa, &bb).unwrap_or_else(|e| panic!("{a}/{b}: {e}"));

    let mut expected_q = a / b;
    let mut expected_r = a % b;
    if expected_r < 0 {
        if b > 0 {
            expected_q -= 1;
            expected_r += b;
        } else {
            expected_q += 1;
            expected_r -= b;
        }
    }
    let (q, r) = aa.try_div_rem_euclidean(&bb).unwrap();
    assert_eq!(q.checked_to_i128(), Some(expected_q), "{a}/{b} quotient");
    assert_eq!(r.checked_to_i128(), Some(expected_r), "{a}/{b} remainder");
}

fn one() -> WideBalanced38 {
    WideBalanced38::from_i128(1)
}

/// `38^k - 1`: its dense representation is all 37s, so the dense top digit
/// is 37. Balanced form is `[-1, 0, ..., 0, 1]` with `k-1` interior zeros.
fn pow38_minus_one(k: usize) -> WideBalanced38 {
    let mut digits = vec![-1i8];
    digits.extend(std::iter::repeat(0i8).take(k.saturating_sub(1)));
    digits.push(1);
    value(&digits)
}

/// Assert an exact expected quotient/remainder, then run the independent
/// BigInt oracle checker on the same digit pair.
fn assert_div_exact(
    a: &WideBalanced38,
    b: &WideBalanced38,
    expected_q: &WideBalanced38,
    expected_r: &WideBalanced38,
    tag: &str,
) {
    let (q, r) = a
        .try_div_rem_euclidean(b)
        .unwrap_or_else(|e| panic!("{tag}: {e}"));
    assert_eq!(&q, expected_q, "{tag}: quotient");
    assert_eq!(&r, expected_r, "{tag}: remainder");
    check_div_rem_digits(a, b, q.as_digits(), r.as_digits())
        .unwrap_or_else(|e| panic!("{tag}: oracle check: {e}"));
}

#[test]
fn basic_cases() {
    let cases: [(i128, i128); 6] = [
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ];
    for (a, b) in cases {
        div_case(a, b);
    }
    println!("CASES division.basic = {}", cases.len());
}

#[test]
fn signed_exact_and_non_exact() {
    let mut cases = 0;
    for a in [7i128, -7, 6, -6, 1, -1, 19, -19] {
        for b in [3i128, -3, 1, -1, 38, -38] {
            div_case(a, b);
            cases += 1;
        }
    }
    println!("CASES division.signed = {cases}");
}

#[test]
fn radix_boundaries() {
    let dividends = [
        1i128,
        17,
        18,
        19,
        20,
        36,
        37,
        38,
        39,
        40,
        38 * 38 - 1,
        38 * 38,
        38 * 38 + 1,
        38 * 38 * 38 - 1,
        38 * 38 * 38,
        38 * 38 * 38 + 1,
        38 * 38 * 38 * 38,
    ];
    let divisors = [
        1i128, 2, 3, 17, 18, 19, 20, 36, 37, 38, 39, 38 * 38 - 1, 38 * 38,
        38 * 38 + 1,
    ];
    let mut cases = 0;
    for &a in &dividends {
        for &b in &divisors {
            for sa in [1i128, -1] {
                for sb in [1i128, -1] {
                    div_case(sa * a, sb * b);
                    cases += 1;
                }
            }
        }
    }
    println!("CASES division.radix_boundaries = {cases}");
}

#[test]
fn powers_of_38() {
    let mut cases = 0;
    for k in 0u32..=4 {
        let a = 38i128.pow(k);
        for j in 0u32..=k {
            let b = 38i128.pow(j);
            for sa in [1i128, -1] {
                for sb in [1i128, -1] {
                    div_case(sa * a, sb * b);
                    cases += 1;
                }
            }
        }
    }
    println!("CASES division.powers_of_38 = {cases}");
}

#[test]
fn divisor_larger_than_dividend() {
    let cases: [(i128, i128); 9] = [
        (1, 38),
        (-1, 38),
        (1, -38),
        (-1, -38),
        (19, 38),
        (-19, 38),
        (37, 38),
        (-37, 38),
        (-1, 1444),
    ];
    for (a, b) in cases {
        div_case(a, b);
    }
    println!("CASES division.divisor_larger = {}", cases.len());
}

/// Regression: remainder exactly `B - 1`, and the dividend immediately below
/// an exact multiple (`B*q - 1`). The latter must return quotient `q-1` and
/// remainder `B-1`, not a truncating or off-by-one answer.
#[test]
fn remainder_b_minus_one_and_below_multiple() {
    let mut cases = 0;
    for &m in &[1usize, 2, 18, 40, 100] {
        for &q_value in &[5i128, 37] {
            let b = value(&random_digits_exact(m, 30_001 + m as u64))
                .try_abs()
                .unwrap();
            let q = WideBalanced38::from_i128(q_value);
            let b_minus_one = b.try_sub(&one()).unwrap();
            if b_minus_one.is_zero() {
                continue; // b = 1: no B-1 remainder
            }
            let exact = b.try_mul(&q).unwrap();

            let at_b_minus_one = exact.try_add(&b_minus_one).unwrap();
            assert_div_exact(
                &at_b_minus_one,
                &b,
                &q,
                &b_minus_one,
                "remainder B-1",
            );
            cases += 1;

            let below = exact.try_sub(&one()).unwrap();
            let q_minus_one = q.try_sub(&one()).unwrap();
            assert_div_exact(&below, &b, &q_minus_one, &b_minus_one, "below multiple");
            cases += 1;
        }
    }
    println!("CASES division.hardening_b_minus_one = {cases}");
}

/// Regression: a divisor whose dense top digit is 37 (`38^m - 1`) and a
/// quotient digit of 37. This stresses the upper end of the 0..=37 search.
#[test]
fn dense_top_37_and_quotient_digit_37() {
    let mut cases = 0;
    for &m in &[1usize, 2, 18, 40, 80] {
        let b = pow38_minus_one(m);
        let q = WideBalanced38::from_i128(37);
        let r = WideBalanced38::from_i128(36);
        let exact = b.try_mul(&q).unwrap();

        let a = exact.try_add(&r).unwrap();
        assert_div_exact(&a, &b, &q, &r, "quotient digit 37");
        cases += 1;

        let b_minus_one = b.try_sub(&one()).unwrap();
        let a_b_minus_one = exact.try_add(&b_minus_one).unwrap();
        assert_div_exact(
            &a_b_minus_one,
            &b,
            &q,
            &b_minus_one,
            "dense-top-37 B-1",
        );
        cases += 1;
    }
    println!("CASES division.hardening_dense_top_37 = {cases}");
}

/// Regression: a 4096-digit dividend smaller than its 4096-digit divisor
/// exercises the fast path and must return `(0, a)`.
#[test]
fn full_width_dividend_smaller_than_divisor() {
    let mut a_digits = random_digits_exact(MAX_OPERAND_DIGITS, 130_001);
    a_digits[MAX_OPERAND_DIGITS - 1] = 1;
    let mut b_digits = random_digits_exact(MAX_OPERAND_DIGITS, 130_002);
    b_digits[MAX_OPERAND_DIGITS - 1] = 19;
    let a = value(&a_digits);
    let b = value(&b_digits);
    assert!(a < b, "constructed dividend must be smaller");

    let (q, r) = a.try_div_rem_euclidean(&b).unwrap();
    assert!(q.is_zero(), "fast-path quotient must be zero");
    assert_eq!(r, a, "fast-path remainder must be the dividend");
    check_div_rem_digits(&a, &b, q.as_digits(), r.as_digits()).unwrap();
    println!("CASES division.hardening_4096_fastpath = 1");
}

/// Regression: the public API, not just the pure width predicate, must reject
/// 4097-digit operands, with the correct error precedence.
#[test]
fn public_policy_rejects_4097_and_precedence() {
    let over = value(&vec![19i8; MAX_OPERAND_DIGITS + 1]);
    let small = WideBalanced38::from_i128(7);
    let zero = WideBalanced38::zero();
    let expected = ArithmeticError::OperandTooLong {
        digits: MAX_OPERAND_DIGITS + 1,
        limit: MAX_OPERAND_DIGITS,
    };

    // Over-limit dividend and over-limit divisor.
    assert_eq!(over.try_div_rem_euclidean(&small), Err(expected));
    assert_eq!(small.try_div_rem_euclidean(&over), Err(expected));

    // Zero divisor is checked before the width policy.
    assert_eq!(
        over.try_div_rem_euclidean(&zero),
        Err(ArithmeticError::DivisionByZero)
    );

    // Width policy is checked before the zero-dividend fast path.
    assert_eq!(zero.try_div_rem_euclidean(&over), Err(expected));

    println!("CASES division.hardening_policy = 4");
}

#[test]
fn large_powers_of_two() {
    // 2^8506 / 2^4253 = 2^4253, exact.
    let a = pow2(8506);
    let b = pow2(4253);
    let expected = pow2(4253);
    let (q, r) = a.try_div_rem_euclidean(&b).expect("2^8506 / 2^4253");
    assert!(r.is_zero());
    assert_eq!(q, expected);
    check_div_rem(&a, &b).unwrap();

    // 2^4253 / 2^1279 = 2^2974, exact. (The A7.0 draft's 1274 was wrong.)
    let a2 = pow2(4253);
    let b2 = pow2(1279);
    let expected2 = pow2(2974);
    let (q2, r2) = a2.try_div_rem_euclidean(&b2).expect("2^4253 / 2^1279");
    assert!(r2.is_zero());
    assert_eq!(q2, expected2);
    check_div_rem(&a2, &b2).unwrap();

    // 2^4253 / (2^2203 + 1), non-exact, oracle-checked.
    let one = WideBalanced38::from_i128(1);
    let divisor = pow2(2203).try_add(&one).unwrap();
    let (q3, r3) = a2.try_div_rem_euclidean(&divisor).unwrap();
    check_div_rem_digits(&a2, &divisor, q3.as_digits(), r3.as_digits()).unwrap();
    println!(
        "2^4253 / (2^2203+1): quotient {} digits, remainder {} digits",
        q3.len(),
        r3.len()
    );

    println!("CASES division.large_powers = 3");
    println!(
        "2^8506 / 2^4253: quotient {} digits, remainder zero",
        q.len()
    );
    println!(
        "2^4253 / 2^1279: quotient {} digits, remainder zero",
        q2.len()
    );
}

#[test]
fn width_matrix() {
    let widths = [1usize, 2, 24, 25, 26, 100, 244, 420, 811, 4096];
    let mut cases = 0;

    for &n in &widths {
        let a = value(&random_digits_exact(n, 10_000 + n as u64));

        // dividend n, divisor 1
        let b1 = value(&random_digits_exact(1, 20_000 + n as u64));
        check_div_rem(&a, &b1).unwrap();
        cases += 1;

        // dividend n, divisor n
        let b2 = value(&random_digits_exact(n, 30_000 + n as u64));
        check_div_rem(&a, &b2).unwrap();
        cases += 1;

        // divisor wider than dividend
        if n < MAX_OPERAND_DIGITS {
            let b3 = value(&random_digits_exact(n + 1, 40_000 + n as u64));
            check_div_rem(&a, &b3).unwrap();
            cases += 1;
        }

        // dividend 2n, divisor n
        if 2 * n <= MAX_OPERAND_DIGITS {
            let big = value(&random_digits_exact(2 * n, 50_000 + n as u64));
            let b4 = value(&random_digits_exact(n, 60_000 + n as u64));
            check_div_rem(&big, &b4).unwrap();
            cases += 1;
        }

        // exact: (b*q) / b
        let m = (n / 2).max(1);
        let b5 = value(&random_digits_exact(m, 70_000 + n as u64));
        let q5 = value(&random_digits_exact(m, 80_000 + n as u64));
        let exact = b5.try_mul(&q5).unwrap();
        let (dq, dr) = exact.try_div_rem_euclidean(&b5).unwrap();
        assert_eq!(dq, q5, "exact quotient at n={n}");
        assert!(dr.is_zero(), "exact remainder at n={n}");
        check_div_rem_digits(&exact, &b5, dq.as_digits(), dr.as_digits()).unwrap();
        cases += 1;
    }

    // Explicit 4096-digit shapes.
    let big = value(&random_digits_exact(4096, 90_001));
    let mid = value(&random_digits_exact(2048, 90_002));
    let (q, r) = big.try_div_rem_euclidean(&mid).unwrap();
    check_div_rem_digits(&big, &mid, q.as_digits(), r.as_digits()).unwrap();
    println!(
        "4096/2048: quotient {} digits, remainder {} digits",
        q.len(),
        r.len()
    );
    cases += 1;

    // Force a nontrivial 4096/4096 case: dividend top digit 19, divisor top
    // digit 1, so the dividend is strictly larger and the quotient is non-zero.
    let mut dividend_digits = random_digits_exact(4096, 90_003);
    dividend_digits[4095] = 19;
    let mut divisor_digits = random_digits_exact(4096, 90_004);
    divisor_digits[4095] = 1;
    let big2 = value(&dividend_digits);
    let big3 = value(&divisor_digits);
    let (q2, r2) = big2.try_div_rem_euclidean(&big3).unwrap();
    check_div_rem_digits(&big2, &big3, q2.as_digits(), r2.as_digits()).unwrap();
    println!(
        "4096/4096: quotient {} digits, remainder {} digits",
        q2.len(),
        r2.len()
    );
    cases += 1;

    println!("CASES division.width_matrix = {cases}");
}

#[test]
fn randomised_division() {
    // Deterministic SplitMix64 seeds; same scheme as the arithmetic suites.
    const SEED_BASE: u64 = 0x0D17_0000_0000_0000;
    let plan: [(usize, usize); 10] = [
        (1, 200),
        (2, 200),
        (24, 200),
        (25, 200),
        (26, 200),
        (100, 100),
        (244, 30),
        (420, 30),
        (811, 10),
        (4096, 4),
    ];
    let mut cases = 0;
    for (n, reps) in plan {
        let m = (n / 2).max(1);
        for i in 0..reps {
            let seed_a = SEED_BASE ^ ((n as u64) << 32) ^ ((i as u64) << 1);
            let seed_b = seed_a ^ 0xA5A5_A5A5_A5A5_A5A5;
            let a = value(&random_digits_exact(n, seed_a));
            let b = value(&random_digits_exact(m, seed_b));
            check_div_rem(&a, &b).unwrap_or_else(|e| {
                panic!("div n={n} m={m} i={i} seed_a={seed_a:#018x} seed_b={seed_b:#018x}: {e}")
            });
            cases += 1;
        }
    }
    println!("CASES division.random = {cases}");
}

#[test]
fn zero_divisor_is_refused_before_allocation() {
    let zero = WideBalanced38::zero();
    let a = WideBalanced38::from_i128(12_345);
    assert_eq!(
        a.try_div_rem_euclidean(&zero),
        Err(ArithmeticError::DivisionByZero)
    );
    assert_eq!(
        zero.try_div_rem_euclidean(&zero),
        Err(ArithmeticError::DivisionByZero)
    );

    // Zero-divisor precedence over the width policy.
    let wide = value(&random_digits_exact(MAX_OPERAND_DIGITS, 7));
    assert_eq!(
        wide.try_div_rem_euclidean(&zero),
        Err(ArithmeticError::DivisionByZero)
    );

    // Zero dividend with a wide, nonzero divisor.
    let wide_divisor = value(&random_digits_exact(MAX_OPERAND_DIGITS, 8));
    assert_eq!(
        zero.try_div_rem_euclidean(&wide_divisor),
        Ok((WideBalanced38::zero(), WideBalanced38::zero()))
    );

    println!("CASES division.error = 4");
}

#[test]
fn division_by_zero_display() {
    assert_eq!(
        format!("{}", ArithmeticError::DivisionByZero),
        "division by zero"
    );
}

/// Confirm the harness rejects a deliberately wrong pair. This keeps the
/// division checks non-vacuous in the same file as the real cases.
#[test]
fn harness_rejects_a_tampered_pair() {
    let a = value(&random_digits_exact(100, 111));
    let b = value(&random_digits_exact(37, 222));
    let (q, r) = a.try_div_rem_euclidean(&b).unwrap();
    check_div_rem_digits(&a, &b, q.as_digits(), r.as_digits()).expect("control pair must pass");

    let wrong_q = q.try_add(&WideBalanced38::from_i128(1)).unwrap();
    let error = check_div_rem_digits(&a, &b, wrong_q.as_digits(), r.as_digits())
        .expect_err("tampered quotient must be rejected");
    assert!(error.contains("quotient mismatch"), "{error}");
}
