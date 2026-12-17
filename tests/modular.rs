//! A8.1 acceptance: native modular reduction, addition, subtraction and
//! multiplication, independently checked against the BigInt oracle.

mod support;

use support::oracle::Oracle;
use support::{
    check_add_mod, check_mod_result, check_mul_mod, check_rem_euclidean,
    check_sub_mod, random_digits_exact, value,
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

fn rem_case(a: i128, m: i128) {
    let modulus = m.abs();
    let native = w(a).try_rem_euclidean(&w(m)).unwrap();
    assert_eq!(
        native.checked_to_i128(),
        Some(a.rem_euclid(modulus)),
        "rem {a} mod {m}"
    );
    check_rem_euclidean(&w(a), &w(m)).unwrap();
}

fn add_case(a: i128, b: i128, m: i128) {
    let modulus = m.abs();
    let native = w(a).try_add_mod(&w(b), &w(m)).unwrap();
    assert_eq!(
        native.checked_to_i128(),
        Some((a + b).rem_euclid(modulus)),
        "add {a} + {b} mod {m}"
    );
    check_add_mod(&w(a), &w(b), &w(m)).unwrap();
}

fn sub_case(a: i128, b: i128, m: i128) {
    let modulus = m.abs();
    let native = w(a).try_sub_mod(&w(b), &w(m)).unwrap();
    assert_eq!(
        native.checked_to_i128(),
        Some((a - b).rem_euclid(modulus)),
        "sub {a} - {b} mod {m}"
    );
    check_sub_mod(&w(a), &w(b), &w(m)).unwrap();
}

fn mul_case(a: i128, b: i128, m: i128) {
    let modulus = m.abs();
    let native = w(a).try_mul_mod(&w(b), &w(m)).unwrap();
    assert_eq!(
        native.checked_to_i128(),
        Some((a * b).rem_euclid(modulus)),
        "mul {a} * {b} mod {m}"
    );
    check_mul_mod(&w(a), &w(b), &w(m)).unwrap();
}

/// Compute one heavy modular multiplication, then check it with the oracle
/// without recomputing the native product.
fn heavy_mul_check(
    a: &WideBalanced38,
    b: &WideBalanced38,
    m: &WideBalanced38,
    label: &str,
) -> WideBalanced38 {
    let native = a
        .try_mul_mod(b, m)
        .unwrap_or_else(|e| panic!("{label}: {e}"));
    let expected = Oracle::mul_mod(
        &Oracle::from_digits(a.as_digits()),
        &Oracle::from_digits(b.as_digits()),
        &Oracle::from_digits(m.as_digits()),
    )
    .expect("nonzero modulus");
    check_mod_result(
        native.as_digits(),
        &expected,
        &Oracle::from_digits(m.as_digits()),
        label,
    )
    .unwrap();
    native
}

#[test]
fn reduction_basics() {
    let values = [
        0i128, 1, -1, 2, -2, 18, -18, 19, -19, 37, -37, 38, -38, 39, -39,
        38 * 38 - 1,
        38 * 38,
        38 * 38 + 1,
        -(38 * 38),
        38 * 38 * 38 - 1,
        38 * 38 * 38,
        38 * 38 * 38 + 1,
    ];
    let moduli = [
        1i128, -1, 2, -2, 3, -3, 5, -5, 7, -7, 18, -18, 19, -19, 37, -37,
        38, -38, 39, -39, 38 * 38 - 1, 38 * 38, 38 * 38 + 1, -(38 * 38),
    ];
    let mut cases = 0;
    for &a in &values {
        for &m in &moduli {
            rem_case(a, m);
            cases += 1;
        }
    }
    println!("CASES modular.rem = {cases}");
}

#[test]
fn addition_and_subtraction_basics() {
    let moduli = [
        1i128, -1, 2, -2, 3, -3, 5, -5, 7, -7, 18, -18, 19, -19, 37, -37,
        38, -38, 39, -39,
    ];
    let mut cases = 0;
    for a in -20i128..=20 {
        for b in -20i128..=20 {
            for &m in &moduli {
                add_case(a, b, m);
                sub_case(a, b, m);
                cases += 2;
            }
        }
    }

    // Explicit required identities.
    for &m in &[2i128, 3, 5, 7, 19, 38, 39, 38 * 38] {
        add_case(m - 1, m - 1, m); // = m-2
        add_case(m - 1, 1, m); // = 0
        sub_case(0, m - 1, m); // = 1
        cases += 3;
    }
    sub_case(1, 2, 5); // = 4
    cases += 1;

    println!("CASES modular.add_sub = {cases}");
}

#[test]
fn multiplication_basics() {
    let moduli = [
        1i128, -1, 2, -2, 3, -3, 5, -5, 7, -7, 19, -19, 38, -38, 39, -39,
    ];
    let mut cases = 0;
    for a in -20i128..=20 {
        for b in -20i128..=20 {
            for &m in &moduli {
                mul_case(a, b, m);
                cases += 1;
            }
        }
    }

    // (m-1)^2 = 1 and (m-1)(m-2) = 2 modulo m.
    for &m in &[2i128, 3, 5, 7, 19, 38, 39, 38 * 38 - 1, 38 * 38, 38 * 38 + 1] {
        let mm = w(m);
        let m_minus_one = mm.try_sub(&one()).unwrap();
        let m_minus_two = m_minus_one.try_sub(&one()).unwrap();

        let square = m_minus_one.try_mul_mod(&m_minus_one, &mm).unwrap();
        assert_eq!(square, one(), "(m-1)^2 mod {m}");
        check_mul_mod(&m_minus_one, &m_minus_one, &mm).unwrap();

        let product = m_minus_one.try_mul_mod(&m_minus_two, &mm).unwrap();
        assert_eq!(
            product.checked_to_i128(),
            Some(2i128.rem_euclid(m)),
            "(m-1)(m-2) mod {m}"
        );
        check_mul_mod(&m_minus_one, &m_minus_two, &mm).unwrap();
        cases += 2;
    }

    println!("CASES modular.mul_basics = {cases}");
}

#[test]
fn modulus_one_and_negative_modulus() {
    let mut cases = 0;
    let one = one();
    let minus_one = w(-1);
    let values = [0i128, 1, -1, 5, -5, 38, -38, 12345, -12345];

    for &a in &values {
        for &b in &values {
            assert!(w(a).try_rem_euclidean(&one).unwrap().is_zero());
            assert!(w(a).try_add_mod(&w(b), &one).unwrap().is_zero());
            assert!(w(a).try_sub_mod(&w(b), &one).unwrap().is_zero());
            assert!(w(a).try_mul_mod(&w(b), &one).unwrap().is_zero());

            assert!(w(a).try_rem_euclidean(&minus_one).unwrap().is_zero());
            assert!(w(a).try_add_mod(&w(b), &minus_one).unwrap().is_zero());
            assert!(w(a).try_sub_mod(&w(b), &minus_one).unwrap().is_zero());
            assert!(w(a).try_mul_mod(&w(b), &minus_one).unwrap().is_zero());
            cases += 8;
        }
    }

    // Negative modulus behaves like its absolute value.
    check_rem_euclidean(&w(-7), &w(-3)).unwrap();
    check_add_mod(&w(-7), &w(5), &w(-38)).unwrap();
    check_sub_mod(&w(-7), &w(5), &w(-38)).unwrap();
    check_mul_mod(&w(-7), &w(5), &w(-38)).unwrap();
    cases += 4;

    println!("CASES modular.modulus_one_negative = {cases}");
}

#[test]
fn powers_of_38_modular() {
    let mut cases = 0;
    for k in 1usize..=4 {
        let m = pow38(k);
        let m_minus_one = m.try_sub(&one()).unwrap();

        check_rem_euclidean(&m, &m).unwrap(); // exact multiple -> 0
        check_rem_euclidean(&m_minus_one, &m).unwrap();
        check_add_mod(&m_minus_one, &m_minus_one, &m).unwrap(); // m-2
        check_mul_mod(&m_minus_one, &m_minus_one, &m).unwrap(); // 1
        cases += 4;
    }
    println!("CASES modular.powers_38 = {cases}");
}

#[test]
fn wide_4096_boundaries() {
    // All-19 is the maximal 4096-digit value: its doubled form is guaranteed
    // to occupy 4097 digits, and its square approaches 8192 digits.
    let m = value(&vec![19i8; MAX_OPERAND_DIGITS]);
    let m_minus_one = m.try_sub(&one()).unwrap();
    let m_minus_two = m_minus_one.try_sub(&one()).unwrap();
    let zero = WideBalanced38::zero();

    // (m-1) + (m-1) = m-2: verify the derived 4097-digit intermediate first.
    let raw_sum = m_minus_one.try_add(&m_minus_one).unwrap();
    assert_eq!(
        raw_sum.len(),
        MAX_OPERAND_DIGITS + 1,
        "addition intermediate must occupy 4097 digits"
    );
    let sum = m_minus_one
        .try_add_mod(&m_minus_one, &m)
        .expect("4096-digit addition");
    assert_eq!(sum, m_minus_two);
    check_add_mod(&m_minus_one, &m_minus_one, &m).unwrap();

    // (m-1)^2 mod m = 1: product is near 8192 digits.
    let square = heavy_mul_check(&m_minus_one, &m_minus_one, &m, "4096 square");
    assert_eq!(square, one());

    // 0 - (m-1) mod m = 1.
    let negated = zero.try_sub_mod(&m_minus_one, &m).unwrap();
    assert_eq!(negated, one());
    check_sub_mod(&zero, &m_minus_one, &m).unwrap();

    // Reduction at 4096 digits.
    assert_eq!(m_minus_one.try_rem_euclidean(&m).unwrap(), m_minus_one);
    check_rem_euclidean(&m_minus_one, &m).unwrap();

    // Random 4096-digit multiplication.
    let a = value(&random_digits_exact(4096, 200_002));
    let b = value(&random_digits_exact(4096, 200_003));
    heavy_mul_check(&a, &b, &m, "4096 random");

    println!("CASES modular.wide_4096 = 6");
}

#[test]
fn randomised_modular() {
    const SEED_BASE: u64 = 0x0A81_0000_0000_0000;
    let plan: [(usize, usize); 11] = [
        (1, 100),
        (2, 100),
        (24, 50),
        (25, 50),
        (26, 50),
        (100, 30),
        (244, 10),
        (420, 10),
        (811, 5),
        (2048, 3),
        (4096, 2),
    ];
    let mut cases = 0;
    for (n, reps) in plan {
        for i in 0..reps {
            let seed_a = SEED_BASE ^ ((n as u64) << 32) ^ ((i as u64) << 1);
            let seed_b = seed_a ^ 0xA5A5_A5A5_A5A5_A5A5;
            let m = value(&random_digits_exact(n, seed_a));
            let a = value(&random_digits_exact(n, seed_b));
            let b = value(&random_digits_exact(n, seed_a ^ 0x5A5A_5A5A_5A5A_5A5A));

            check_rem_euclidean(&a, &m)
                .unwrap_or_else(|e| panic!("rem n={n} i={i}: {e}"));
            check_add_mod(&a, &b, &m)
                .unwrap_or_else(|e| panic!("add n={n} i={i}: {e}"));
            check_sub_mod(&a, &b, &m)
                .unwrap_or_else(|e| panic!("sub n={n} i={i}: {e}"));
            check_mul_mod(&a, &b, &m)
                .unwrap_or_else(|e| panic!("mul n={n} i={i}: {e}"));
            cases += 4;
        }
    }
    println!("CASES modular.random = {cases}");
}

#[test]
fn policy_and_error_precedence() {
    let over = value(&vec![19i8; MAX_OPERAND_DIGITS + 1]);
    let small = w(7);
    let zero = WideBalanced38::zero();
    let one = one();
    let expected = ArithmeticError::OperandTooLong {
        digits: MAX_OPERAND_DIGITS + 1,
        limit: MAX_OPERAND_DIGITS,
    };

    // Zero modulus, for every operation.
    assert_eq!(
        small.try_rem_euclidean(&zero),
        Err(ArithmeticError::DivisionByZero)
    );
    assert_eq!(
        small.try_add_mod(&small, &zero),
        Err(ArithmeticError::DivisionByZero)
    );
    assert_eq!(
        small.try_sub_mod(&small, &zero),
        Err(ArithmeticError::DivisionByZero)
    );
    assert_eq!(
        small.try_mul_mod(&small, &zero),
        Err(ArithmeticError::DivisionByZero)
    );

    // Over-limit public operands.
    assert_eq!(over.try_rem_euclidean(&small), Err(expected));
    assert_eq!(small.try_rem_euclidean(&over), Err(expected));
    assert_eq!(over.try_add_mod(&small, &small), Err(expected));
    assert_eq!(small.try_sub_mod(&over, &small), Err(expected));
    assert_eq!(small.try_mul_mod(&small, &over), Err(expected));

    // Zero modulus is checked before width.
    assert_eq!(
        over.try_add_mod(&small, &zero),
        Err(ArithmeticError::DivisionByZero)
    );

    // Modulus one fast path.
    assert!(small.try_rem_euclidean(&one).unwrap().is_zero());
    assert!(small.try_add_mod(&small, &one).unwrap().is_zero());
    assert!(small.try_sub_mod(&small, &one).unwrap().is_zero());
    assert!(small.try_mul_mod(&small, &one).unwrap().is_zero());

    println!("CASES modular.policy = 15");
}

#[test]
fn modular_negative_controls() {
    let a = value(&random_digits_exact(100, 300_001));
    let b = value(&random_digits_exact(100, 300_002));
    let m = value(&random_digits_exact(100, 300_003))
        .try_abs()
        .unwrap();
    let expected = Oracle::mul_mod(
        &Oracle::from_digits(a.as_digits()),
        &Oracle::from_digits(b.as_digits()),
        &Oracle::from_digits(m.as_digits()),
    )
    .expect("nonzero modulus");
    let om = Oracle::from_digits(m.as_digits());

    let good = a.try_mul_mod(&b, &m).unwrap();
    check_mod_result(good.as_digits(), &expected, &om, "control").unwrap();

    let wrong = good.try_add(&one()).unwrap();
    assert!(
        check_mod_result(wrong.as_digits(), &expected, &om, "tampered").is_err(),
        "tampered modular result must be rejected"
    );

    let mut raw = good.as_digits().to_vec();
    raw.push(0);
    assert!(
        check_mod_result(&raw, &expected, &om, "non-canonical").is_err(),
        "non-canonical modular result must be rejected"
    );

    println!("CASES modular.negative_controls = 2");
}
