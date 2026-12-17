//! Adversarial differential audit of Rust Euclidean division.
//!
//! Every case compares `WideBalanced38::try_div_rem_euclidean` against the
//! independent BigUint oracle (`support::check_div_rem`), which also checks
//! canonicality, `a = b*q + r`, and `0 <= r < |b|`.
//!
//! This is differential testing, not a refinement proof.

mod support;

use support::oracle::{BigInt, Oracle};
use support::{
    check_div_rem, check_div_rem_digits, pow2, random_digits_exact, value, Rng,
};
use wide_b38::{ArithmeticError, WideBalanced38, MAX_OPERAND_DIGITS};

/// A positive value with exactly `width` digits (top digit forced to 1).
fn positive_exact_width(width: usize, seed: u64) -> WideBalanced38 {
    let mut digits = random_digits_exact(width, seed);
    if let Some(last) = digits.last_mut() {
        *last = 1;
    }
    value(&digits)
}

fn with_sign(value: &WideBalanced38, negate: bool) -> WideBalanced38 {
    if negate {
        value.try_neg().expect("negation must fit")
    } else {
        value.clone()
    }
}

/// Category A — every canonical pair of width <= 2.
#[test]
fn exhaustive_width_two_pairs() {
    let mut values = Vec::with_capacity(1444);
    values.push(WideBalanced38::zero());
    for d in -18..=19 {
        if d != 0 {
            values.push(value(&[d]));
        }
    }
    for hi in -18..=19 {
        if hi != 0 {
            for lo in -18..=19 {
                values.push(value(&[lo, hi]));
            }
        }
    }
    assert_eq!(values.len(), 1444, "canonical width<=2 count");

    let mut cases = 0u64;
    for a in &values {
        for b in &values {
            if b.is_zero() {
                continue;
            }
            check_div_rem(a, b).unwrap_or_else(|e| {
                panic!("A: a={:?} b={:?}: {e}", a.as_digits(), b.as_digits())
            });
            cases += 1;
        }
    }
    assert_eq!(cases, 2_083_692, "exhaustive pair count");
    println!("CASES div_adversarial.exhaustive_width2 = {cases}");
}

/// Category C — large-width sign and remainder matrix.
#[test]
fn large_width_sign_remainder_matrix() {
    let widths = [25usize, 100, 1024, 2048, 4096];
    let one = WideBalanced38::from_i128(1);
    let q37 = WideBalanced38::from_i128(37);
    let mut cases = 0u64;

    for &w in &widths {
        let b_pos = positive_exact_width(w, 20261130 + w as u64 * 7);
        let b_minus_one = b_pos.try_sub(&one).expect("b-1 fits");
        let mut targets: Vec<(WideBalanced38, &'static str)> = Vec::new();
        targets.push((b_pos.clone(), "q1 exact"));
        targets.push((b_pos.try_add(&one).expect("b+1 fits"), "q1 r1"));
        targets.push((
            b_pos
                .try_add(&b_minus_one)
                .expect("b+(b-1) fits"),
            "q1 rB-1",
        ));
        if let Ok(prod) = b_pos.try_mul(&q37) {
            if prod.len() <= MAX_OPERAND_DIGITS {
                targets.push((prod.clone(), "q37 exact"));
                if let Ok(a) = prod.try_add(&one) {
                    if a.len() <= MAX_OPERAND_DIGITS {
                        targets.push((a, "q37 r1"));
                    }
                }
                if let Ok(a) = prod.try_add(&b_minus_one) {
                    if a.len() <= MAX_OPERAND_DIGITS {
                        targets.push((a, "q37 rB-1"));
                    }
                }
            }
        }

        for &a_neg in &[false, true] {
            for &b_neg in &[false, true] {
                let b = with_sign(&b_pos, b_neg);
                for (a_pos, label) in &targets {
                    let a = with_sign(a_pos, a_neg);
                    check_div_rem(&a, &b).unwrap_or_else(|e| {
                        panic!(
                            "C {label} w={w} a_neg={a_neg} b_neg={b_neg}: {e}"
                        )
                    });
                    cases += 1;
                }
            }
        }
    }
    println!("CASES div_adversarial.large_width = {cases}");
}

/// Category D — fixed-seed random corpus across widths.
#[test]
fn random_corpus() {
    let widths = [
        1usize, 2, 3, 24, 25, 26, 100, 244, 420, 811, 1024, 2048, 4096,
    ];
    let base_seed = 20261130u64;
    let mut cases = 0u64;

    for &w in &widths {
        for case in 0..64u64 {
            let a_pos =
                positive_exact_width(w, base_seed + w as u64 * 1000 + case * 2);
            let b_pos = positive_exact_width(
                w,
                base_seed + w as u64 * 1000 + case * 2 + 1,
            );
            for &a_neg in &[false, true] {
                for &b_neg in &[false, true] {
                    let a = with_sign(&a_pos, a_neg);
                    let b = with_sign(&b_pos, b_neg);
                    check_div_rem(&a, &b).unwrap_or_else(|e| {
                        panic!(
                            "D w={w} case={case} a_neg={a_neg} b_neg={b_neg}: {e}"
                        )
                    });
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 3_328, "random corpus count");
    println!("CASES div_adversarial.random = {cases}");
}

/// Category E — boundary, policy and error-precedence cases.
#[test]
fn boundary_and_policy_cases() {
    let one = WideBalanced38::from_i128(1);
    let zero = WideBalanced38::zero();
    let max = value(&vec![19i8; MAX_OPERAND_DIGITS]);
    let max_minus_one = max.try_sub(&one).expect("max-1 fits");
    let over = value(&vec![19i8; MAX_OPERAND_DIGITS + 1]);
    let mut cases = 0u64;

    for (a, b, label) in [
        (&zero, &one, "zero dividend"),
        (&max, &one, "max/1"),
        (&one, &max, "1/max"),
        (&max, &max, "max/max"),
        (&max_minus_one, &max, "(max-1)/max"),
    ] {
        check_div_rem(a, b)
            .unwrap_or_else(|e| panic!("E {label}: {e}"));
        cases += 1;
    }

    let expected = ArithmeticError::OperandTooLong {
        digits: MAX_OPERAND_DIGITS + 1,
        limit: MAX_OPERAND_DIGITS,
    };
    assert_eq!(over.try_div_rem_euclidean(&one), Err(expected));
    assert_eq!(one.try_div_rem_euclidean(&over), Err(expected));
    assert_eq!(
        over.try_div_rem_euclidean(&zero),
        Err(ArithmeticError::DivisionByZero)
    );
    assert_eq!(zero.try_div_rem_euclidean(&over), Err(expected));

    for &w in &[1usize, 100] {
        let b = positive_exact_width(w, 20261130 + w as u64);
        let b_minus_one = b.try_sub(&one).expect("b-1 fits");
        let b_plus_one = b.try_add(&one).expect("b+1 fits");
        for (a, label) in [
            (b_minus_one, "B-1"),
            (b.clone(), "B"),
            (b_plus_one, "B+1"),
        ] {
            check_div_rem(&a, &b)
                .unwrap_or_else(|e| panic!("E {label} w={w}: {e}"));
            cases += 1;
        }
        let q37 = WideBalanced38::from_i128(37);
        let prod = b.try_mul(&q37).expect("37b fits");
        for (a, label) in [
            (prod.clone(), "q37 exact"),
            (prod.try_add(&one).expect("37b+1 fits"), "q37 r1"),
            (prod.try_sub(&one).expect("37b-1 fits"), "q37 r37"),
        ] {
            check_div_rem(&a, &b)
                .unwrap_or_else(|e| panic!("E {label} w={w}: {e}"));
            cases += 1;
        }
    }

    for k in 0..=4 {
        let a = WideBalanced38::from_i128(38i128.pow(k));
        check_div_rem(&a, &one).expect("38^k / 1");
        cases += 1;
        check_div_rem(&a, &WideBalanced38::from_i128(37))
            .expect("38^k / 37");
        cases += 1;
    }

    for p in [127usize, 521, 1279, 2203, 4253] {
        let a = pow2(p);
        check_div_rem(&a, &one).expect("2^p / 1");
        cases += 1;
        check_div_rem(&a, &WideBalanced38::from_i128(37))
            .expect("2^p / 37");
        cases += 1;
        check_div_rem(&a, &a).expect("2^p / 2^p");
        cases += 1;
    }

    println!("CASES div_adversarial.boundaries = {cases}");
}

/// Category F — negative controls and the oracle's own i128 cross-check.
#[test]
fn negative_controls_and_oracle_crosscheck() {
    let one = WideBalanced38::from_i128(1);
    let mut rng = Rng::new(20261130);
    let mut controls = 0u64;

    for _ in 0..100 {
        let w = 1 + (rng.next_u64() % 100) as usize;
        let a = positive_exact_width(w, rng.next_u64());
        let b = positive_exact_width(w, rng.next_u64());
        let (q, r) = a.try_div_rem_euclidean(&b).expect("control division");
        check_div_rem(&a, &b).expect("untampered control must pass");

        let q_plus = q.try_add(&one).expect("q+1 fits");
        assert!(
            check_div_rem_digits(&a, &b, q_plus.as_digits(), r.as_digits())
                .is_err(),
            "tampered quotient was accepted"
        );

        let r_plus = r.try_add(&one).expect("r+1 fits");
        assert!(
            check_div_rem_digits(&a, &b, q.as_digits(), r_plus.as_digits())
                .is_err(),
            "tampered remainder was accepted"
        );

        if !q.is_zero() {
            let mut digits = q.as_digits().to_vec();
            if let Some(d) = digits.first_mut() {
                *d = if *d == 19 { 18 } else { *d + 1 };
            }
            let tampered = value(&digits);
            assert!(
                check_div_rem_digits(
                    &a,
                    &b,
                    tampered.as_digits(),
                    r.as_digits()
                )
                .is_err(),
                "flipped quotient digit was accepted"
            );
        }
        controls += 1;
    }

    let mut rng = Rng::new(20261131);
    let mut meta = 0u64;
    for _ in 0..10_000 {
        let a = (rng.next_u64() % 2_000_001) as i128 - 1_000_000;
        let mut b = (rng.next_u64() % 2_000_001) as i128 - 1_000_000;
        if b == 0 {
            b = 1;
        }
        let expected_q = a.div_euclid(b);
        let expected_r = a.rem_euclid(b);
        let oa = Oracle::from_bigint(BigInt::from(a));
        let ob = Oracle::from_bigint(BigInt::from(b));
        let (oq, or) =
            Oracle::div_rem_euclidean(&oa, &ob).expect("oracle division");
        assert_eq!(
            oq.to_bigint(),
            BigInt::from(expected_q),
            "oracle q at a={a} b={b}"
        );
        assert_eq!(
            or.to_bigint(),
            BigInt::from(expected_r),
            "oracle r at a={a} b={b}"
        );
        meta += 1;
    }

    println!("CASES div_adversarial.negative_controls = {controls}");
    println!("CASES div_adversarial.oracle_i128 = {meta}");
}
