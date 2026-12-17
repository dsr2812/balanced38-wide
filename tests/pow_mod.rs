//! A8.3 acceptance: native radix-38 modular exponentiation, checked against
//! the independent BigInt oracle.

mod support;

use support::oracle::Oracle;
use support::{
    check_mod_result, check_pow_mod, random_digits_exact, value,
};
use wide_b38::{ArithmeticError, WideBalanced38, MAX_OPERAND_DIGITS};

fn w(v: i128) -> WideBalanced38 {
    WideBalanced38::from_i128(v)
}

fn one() -> WideBalanced38 {
    w(1)
}

fn pow38(k: usize) -> WideBalanced38 {
    let mut digits = vec![0i8; k];
    digits.push(1);
    value(&digits)
}

/// Small independent third lane: i128 square-and-multiply, plus the BigInt
/// oracle check.
fn pow_case(base: i128, exponent: i128, modulus: i128) {
    let bb = w(base);
    let ee = w(exponent);
    let mm = w(modulus);
    check_pow_mod(&bb, &ee, &mm).unwrap();

    let m_abs = modulus.abs();
    let native = bb.try_pow_mod(&ee, &mm).unwrap();
    if m_abs == 1 {
        assert!(native.is_zero(), "{base}^{exponent} mod {modulus}");
        return;
    }
    let mut exp = exponent as u32;
    let mut acc = 1i128;
    let mut power = ((base % m_abs) + m_abs) % m_abs;
    while exp > 0 {
        if exp & 1 == 1 {
            acc = (acc * power) % m_abs;
        }
        power = (power * power) % m_abs;
        exp >>= 1;
    }
    assert_eq!(
        native.checked_to_i128(),
        Some(acc),
        "{base}^{exponent} mod {modulus}"
    );
}

#[test]
fn basic_cases() {
    let moduli = [1i128, 2, 3, 5, 7, 18, 19, 37, 38, 39];
    let bases = [0i128, 1, -1, 2, -2, 3, 18, -18, 19, -19];
    let exponents = [0i128, 1, 2, 3, 4, 5, 37, 38, 39];
    let mut cases = 0;
    for &m in &moduli {
        for &b in &bases {
            for &e in &exponents {
                pow_case(b, e, m);
                cases += 1;
            }
        }
    }

    // Explicit contract anchors.
    assert_eq!(w(0).try_pow_mod(&w(0), &w(7)).unwrap(), one());
    assert!(w(0).try_pow_mod(&w(0), &w(1)).unwrap().is_zero());
    assert!(w(0).try_pow_mod(&w(5), &w(7)).unwrap().is_zero());
    assert_eq!(w(1).try_pow_mod(&w(5), &w(7)).unwrap(), one());
    assert_eq!(w(-1).try_pow_mod(&w(4), &w(7)).unwrap(), one());
    assert_eq!(w(-1).try_pow_mod(&w(5), &w(7)).unwrap(), w(6));
    assert_eq!(w(2).try_pow_mod(&w(0), &w(7)).unwrap(), one());
    assert_eq!(w(2).try_pow_mod(&w(1), &w(7)).unwrap(), w(2));
    cases += 9;

    println!("CASES pow.basic = {cases}");
}

#[test]
fn small_exhaustive() {
    let moduli = [1i128, 2, 3, 5, 7, 18, 19, 37, 38, 39];
    let mut cases = 0;
    for b in -10i128..=10 {
        for e in 0i128..=8 {
            for &m in &moduli {
                pow_case(b, e, m);
                cases += 1;
            }
        }
    }
    println!("CASES pow.small_exhaustive = {cases}");
}

#[test]
fn negative_values_and_exponent_rejection() {
    let moduli = [2i128, 3, 5, 7, 18, 19, 37, 38, 39, -3, -7, -38];
    let bases = [-1i128, -2, -7, -19, 2, 7];
    let exponents = [0i128, 1, 2, 3, 4, 5];
    let mut cases = 0;
    for &m in &moduli {
        for &b in &bases {
            for &e in &exponents {
                pow_case(b, e, m);
                cases += 1;
            }
        }
    }

    for &m in &[1i128, 2, 7, 38] {
        assert_eq!(
            w(2).try_pow_mod(&w(-1), &w(m)),
            Err(ArithmeticError::NegativeExponent)
        );
        // Negative exponent with modulus one remains a negative-exponent error.
        cases += 1;
    }

    // Negative base with zero exponent.
    assert_eq!(w(-7).try_pow_mod(&w(0), &w(38)).unwrap(), one());
    cases += 1;

    println!("CASES pow.negative = {cases}");
}

#[test]
fn radix_boundaries_and_interior_zeros() {
    let mut cases = 0;
    for k in 1usize..=4 {
        let m = pow38(k);
        let p = pow38(k);
        let p_minus = p.try_sub(&one()).unwrap();
        let p_plus = p.try_add(&one()).unwrap();

        for exponent in [&p_minus, &p, &p_plus] {
            for base in [w(2), w(3), w(38), w(-2)] {
                check_pow_mod(&base, exponent, &m).unwrap();
                cases += 1;
            }
        }
    }

    // Long zero runs and sparse exponents.
    for k in [10usize, 50, 100, 244] {
        let exponent = pow38(k);
        let exponent_plus = exponent.try_add(&one()).unwrap();
        check_pow_mod(&w(2), &exponent, &w(38)).unwrap();
        check_pow_mod(&w(2), &exponent_plus, &w(38)).unwrap();
        cases += 2;
    }

    // Dense maximum-positive digits and positive values with negative digits.
    for n in [24usize, 25, 26, 100] {
        let max_digits = value(&vec![19i8; n]);
        let negative_digits = {
            let mut d = vec![-18i8; n - 1];
            d.push(1);
            value(&d)
        };
        check_pow_mod(&w(2), &max_digits, &w(38)).unwrap();
        check_pow_mod(&w(3), &negative_digits, &w(38)).unwrap();
        cases += 2;
    }

    println!("CASES pow.radix_boundaries = {cases}");
}

#[test]
fn large_exponents_with_small_moduli() {
    let mut cases = 0;
    for (n, seed) in [(100usize, 10_001u64), (244, 10_002), (420, 10_003), (811, 10_004)] {
        let exponent = value(&random_digits_exact(n, seed)).try_abs().unwrap();
        for base in [w(2), w(3), w(-2)] {
            for modulus in [w(7), w(38)] {
                check_pow_mod(&base, &exponent, &modulus).unwrap();
                cases += 1;
            }
        }
    }

    // A 4096-digit exponent with a one-digit modulus exercises the exponent
    // width without the infeasible 4096/4096 modular multiplication cost.
    let exponent = value(&random_digits_exact(4096, 10_005))
        .try_abs()
        .unwrap();
    check_pow_mod(&w(3), &exponent, &w(7)).unwrap();
    check_pow_mod(&w(3), &exponent, &w(38)).unwrap();
    cases += 2;

    println!("CASES pow.large_exponents = {cases}");
}

#[test]
fn wide_operands_with_small_exponents() {
    let mut cases = 0;

    // 4096-digit base and modulus, exponent 1.
    let base = value(&random_digits_exact(4096, 20_001));
    let modulus = value(&random_digits_exact(4096, 20_002))
        .try_abs()
        .unwrap();
    check_pow_mod(&base, &w(1), &modulus).unwrap();
    cases += 1;

    // Zero exponent at full modulus width.
    check_pow_mod(&base, &w(0), &modulus).unwrap();
    cases += 1;

    // 2048-digit base and modulus, exponent 2 (one modular multiplication).
    let base2 = value(&random_digits_exact(2048, 20_003));
    let modulus2 = value(&random_digits_exact(2048, 20_004))
        .try_abs()
        .unwrap();
    check_pow_mod(&base2, &w(2), &modulus2).unwrap();
    cases += 1;

    // 811-digit base and modulus, exponent 3 (repeated squaring).
    let base3 = value(&random_digits_exact(811, 20_005));
    let modulus3 = value(&random_digits_exact(811, 20_006))
        .try_abs()
        .unwrap();
    check_pow_mod(&base3, &w(3), &modulus3).unwrap();
    cases += 1;

    println!("CASES pow.wide_operands = {cases}");
}

#[test]
fn policy_and_error_precedence() {
    let over = value(&vec![19i8; MAX_OPERAND_DIGITS + 1]);
    let over_8192 = value(&vec![19i8; 2 * MAX_OPERAND_DIGITS]);
    let small = w(7);
    let zero = WideBalanced38::zero();
    let one = one();
    let expected = ArithmeticError::OperandTooLong {
        digits: MAX_OPERAND_DIGITS + 1,
        limit: MAX_OPERAND_DIGITS,
    };

    // Zero modulus for every shape.
    assert_eq!(
        small.try_pow_mod(&small, &zero),
        Err(ArithmeticError::DivisionByZero)
    );

    // Over-width public base, exponent and modulus.
    assert_eq!(over.try_pow_mod(&small, &small), Err(expected));
    assert_eq!(small.try_pow_mod(&over, &small), Err(expected));
    assert_eq!(small.try_pow_mod(&small, &over), Err(expected));

    // An 8192-digit public operand is still rejected; the private allowance
    // does not leak into the public API.
    let over_8192_expected = ArithmeticError::OperandTooLong {
        digits: 2 * MAX_OPERAND_DIGITS,
        limit: MAX_OPERAND_DIGITS,
    };
    assert_eq!(
        over_8192.try_pow_mod(&small, &small),
        Err(over_8192_expected)
    );
    assert_eq!(
        small.try_pow_mod(&over_8192, &small),
        Err(over_8192_expected)
    );
    assert_eq!(
        small.try_pow_mod(&small, &over_8192),
        Err(over_8192_expected)
    );

    // Display contract for the new error variant.
    assert_eq!(
        format!("{}", ArithmeticError::NegativeExponent),
        "negative exponent"
    );

    // Zero modulus is checked before width.
    assert_eq!(
        over.try_pow_mod(&small, &zero),
        Err(ArithmeticError::DivisionByZero)
    );

    // Negative exponent with modulus one is still a negative exponent.
    assert_eq!(
        small.try_pow_mod(&w(-1), &one),
        Err(ArithmeticError::NegativeExponent)
    );

    // Zero exponent with modulus one.
    assert!(small.try_pow_mod(&zero, &one).unwrap().is_zero());

    // 0^0 with modulus > 1.
    assert_eq!(zero.try_pow_mod(&zero, &w(7)).unwrap(), one);

    // Exactly 4096-digit base and modulus, exponent 1: accepted.
    let base_4096 = value(&random_digits_exact(4096, 30_001));
    let modulus_4096 = value(&random_digits_exact(4096, 30_002))
        .try_abs()
        .unwrap();
    assert!(base_4096.try_pow_mod(&w(1), &modulus_4096).is_ok());

    // Over-width negative exponent: width is checked before the sign.
    let negative_over = value(&vec![-18i8; MAX_OPERAND_DIGITS + 1]);
    assert_eq!(
        small.try_pow_mod(&negative_over, &small),
        Err(expected)
    );

    println!("CASES pow.policy = 15");
}

#[test]
fn negative_controls() {
    let base = w(2);
    let exponent = w(10);
    let modulus = w(7);
    let oracle_modulus = Oracle::from_digits(modulus.as_digits());
    let expected = Oracle::pow_mod(
        &Oracle::from_digits(base.as_digits()),
        &Oracle::from_digits(exponent.as_digits()),
        &oracle_modulus,
    )
    .expect("nonzero modulus");

    let good = base.try_pow_mod(&exponent, &modulus).unwrap();
    check_mod_result(good.as_digits(), &expected, &oracle_modulus, "control").unwrap();

    let wrong = good.try_add(&one()).unwrap();
    assert!(
        check_mod_result(wrong.as_digits(), &expected, &oracle_modulus, "tampered").is_err(),
        "tampered result must be rejected"
    );

    let mut raw = good.as_digits().to_vec();
    raw.push(0);
    assert!(
        check_mod_result(&raw, &expected, &oracle_modulus, "noncanonical").is_err(),
        "non-canonical result must be rejected"
    );

    let out_of_range = good.try_add(&modulus).unwrap();
    assert!(
        check_mod_result(
            out_of_range.as_digits(),
            &expected,
            &oracle_modulus,
            "out-of-range"
        )
        .is_err(),
        "out-of-range result must be rejected"
    );

    println!("CASES pow.negative_controls = 3");
}
