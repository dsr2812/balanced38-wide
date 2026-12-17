//! Reach and boundary probe for the three arithmetic lanes.
//!
//! Boundary evidence, not a proof.

mod support;

use support::oracle::{BigInt, Oracle};
use support::value;
use wide_b38::{ArithmeticError, WideBalanced38, MAX_OPERAND_DIGITS};

/// `min = -18*(38^n - 1)/37`, `max = 19*(38^n - 1)/37`.
fn reach_formula(n: usize) -> (BigInt, BigInt) {
    let s = BigInt::from(38).pow(n as u32);
    let s_minus_one = s - BigInt::from(1);
    let min = (BigInt::from(-18) * s_minus_one.clone()) / BigInt::from(37);
    let max = (BigInt::from(19) * s_minus_one) / BigInt::from(37);
    (min, max)
}

/// All canonical sequences of length <= `max_len`, little-endian.
fn canonical_sequences(max_len: usize) -> Vec<Vec<i8>> {
    let mut out = vec![Vec::new()];
    for len in 1..=max_len {
        let total = 38usize.pow(len as u32);
        for code in 0..total {
            let mut x = code;
            let mut digits = Vec::with_capacity(len);
            for _ in 0..len {
                digits.push((x % 38) as i8 - 18);
                x /= 38;
            }
            if digits.last() != Some(&0) {
                out.push(digits);
            }
        }
    }
    out
}

#[test]
fn small_range_identity() {
    for n in 1..=3usize {
        let sequences = canonical_sequences(n);
        assert_eq!(sequences.len(), 38usize.pow(n as u32), "count at n={n}");

        let mut oracle_values = Vec::with_capacity(sequences.len());
        for digits in &sequences {
            let native = WideBalanced38::try_from_digits(digits.clone())
                .expect("canonical sequence");
            assert_eq!(
                native.as_digits(),
                digits.as_slice(),
                "constructor changed a canonical sequence at n={n}"
            );
            oracle_values.push(Oracle::from_digits(digits).to_bigint());
        }

        oracle_values.sort();
        oracle_values.dedup();
        assert_eq!(
            oracle_values.len(),
            38usize.pow(n as u32),
            "distinct values at n={n}"
        );

        let (min, max) = reach_formula(n);
        assert_eq!(oracle_values.first(), Some(&min), "min at n={n}");
        assert_eq!(oracle_values.last(), Some(&max), "max at n={n}");
        for pair in oracle_values.windows(2) {
            assert_eq!(
                pair[1].clone() - pair[0].clone(),
                BigInt::from(1),
                "gap in the range at n={n}"
            );
        }
        println!(
            "CASES reach.small_range n={n} count={} min={} max={}",
            oracle_values.len(),
            min,
            max
        );
    }
}

#[test]
fn endpoints_4096() {
    let width = MAX_OPERAND_DIGITS;
    let max_digits = vec![19i8; width];
    let min_digits = vec![-18i8; width];
    let max = value(&max_digits);
    let min = value(&min_digits);
    let one = WideBalanced38::from_i128(1);
    let zero = WideBalanced38::zero();

    let (min_expected, max_expected) = reach_formula(width);
    assert_eq!(
        Oracle::from_digits(max.as_digits()).to_bigint(),
        max_expected,
        "max value"
    );
    assert_eq!(
        Oracle::from_digits(min.as_digits()).to_bigint(),
        min_expected,
        "min value"
    );

    assert_eq!(max_expected.bits(), 21_495, "max bit length");
    assert_eq!(
        max_expected.to_str_radix(10).len(),
        6_471,
        "max decimal digits"
    );
    assert_eq!(min_expected.bits(), 21_495, "min magnitude bit length");
    assert_eq!(
        min_expected.magnitude().to_str_radix(10).len(),
        6_471,
        "min magnitude decimal digits"
    );

    let max_plus_one = max.try_add(&one).expect("max+1 total");
    let min_minus_one = min.try_sub(&one).expect("min-1 total");
    let neg_max = max.try_neg().expect("neg(max) total");
    let neg_min = min.try_neg().expect("neg(min) total");
    let abs_min = min.try_abs().expect("abs(min)");

    assert_eq!(max_plus_one.len(), width + 1, "max+1 length");
    assert_eq!(min_minus_one.len(), width + 1, "min-1 length");
    assert_eq!(neg_max.len(), width + 1, "neg(max) length");
    assert_eq!(neg_min.len(), width, "neg(min) length");
    assert_eq!(abs_min, neg_min, "abs(min) = neg(min)");

    assert_eq!(
        Oracle::from_digits(max_plus_one.as_digits()).to_bigint(),
        max_expected.clone() + BigInt::from(1),
        "max+1 value"
    );
    assert_eq!(
        Oracle::from_digits(min_minus_one.as_digits()).to_bigint(),
        min_expected.clone() - BigInt::from(1),
        "min-1 value"
    );
    assert_eq!(
        Oracle::from_digits(neg_max.as_digits()).to_bigint(),
        -max_expected.clone(),
        "neg(max) value"
    );
    assert_eq!(
        Oracle::from_digits(neg_min.as_digits()).to_bigint(),
        -min_expected.clone(),
        "neg(min) value"
    );

    let max_minus_one = max.try_sub(&one).expect("max-1");
    let min_plus_one = min.try_add(&one).expect("min+1");
    assert_eq!(max_minus_one.len(), width, "max-1 length");
    assert_eq!(min_plus_one.len(), width, "min+1 length");
    assert_eq!(
        Oracle::from_digits(max_minus_one.as_digits()).to_bigint(),
        max_expected.clone() - BigInt::from(1),
        "max-1 value"
    );
    assert_eq!(
        Oracle::from_digits(min_plus_one.as_digits()).to_bigint(),
        min_expected.clone() + BigInt::from(1),
        "min+1 value"
    );

    assert_eq!(
        neg_max.try_neg().expect("double negation").as_digits(),
        max.as_digits(),
        "neg(neg(max))"
    );
    assert_eq!(
        zero.try_neg().expect("neg(zero)").as_digits(),
        zero.as_digits(),
        "neg(zero)"
    );

    println!(
        "CASES reach.endpoints_4096 max_bits={} max_decimals={} max_plus_one_len={} min_minus_one_len={} neg_max_len={} neg_min_len={}",
        max_expected.bits(),
        max_expected.to_str_radix(10).len(),
        max_plus_one.len(),
        min_minus_one.len(),
        neg_max.len(),
        neg_min.len()
    );
}

#[test]
fn operation_boundaries() {
    let width = MAX_OPERAND_DIGITS;
    let max = value(&vec![19i8; width]);
    let min = value(&vec![-18i8; width]);
    let one = WideBalanced38::from_i128(1);
    let zero = WideBalanced38::zero();
    let max_plus_one = max.try_add(&one).expect("max+1 total");
    let min_minus_one = min.try_sub(&one).expect("min-1 total");
    let too_long = ArithmeticError::OperandTooLong {
        digits: width + 1,
        limit: width,
    };

    assert!(max.try_mul(&one).is_ok(), "4096-digit multiply accepted");
    assert!(max.try_div_rem_euclidean(&one).is_ok(), "4096-digit divide accepted");
    assert!(max.try_add_mod(&one, &one).is_ok(), "4096-digit add_mod accepted");

    assert_eq!(
        max_plus_one.try_mul(&one),
        Err(too_long),
        "mul refuses 4097"
    );
    assert_eq!(
        max_plus_one.try_div_rem_euclidean(&one),
        Err(too_long),
        "div refuses 4097"
    );
    assert_eq!(
        max_plus_one.try_rem_euclidean(&one),
        Err(too_long),
        "rem refuses 4097"
    );
    assert_eq!(
        max_plus_one.try_add_mod(&one, &one),
        Err(too_long),
        "add_mod refuses 4097"
    );
    assert_eq!(
        max_plus_one.try_mul_mod(&one, &one),
        Err(too_long),
        "mul_mod refuses 4097"
    );
    assert_eq!(
        max_plus_one.try_pow_mod(&one, &one),
        Err(too_long),
        "pow_mod refuses 4097"
    );

    assert_eq!(
        max_plus_one.try_mul(&zero),
        Err(too_long),
        "policy refusal is unconditional"
    );

    // Total operations stay total at 4097 digits.
    assert!(max_plus_one.try_add(&one).is_ok(), "add 4097");
    assert!(max_plus_one.try_sub(&one).is_ok(), "sub 4097");
    assert!(max_plus_one.try_neg().is_ok(), "neg 4097");
    assert!(max_plus_one.try_abs().is_ok(), "abs 4097");
    assert!(min_minus_one.try_add(&one).is_ok(), "min-1 + 1");
    assert!(min_minus_one.try_neg().is_ok(), "neg(min-1)");

    println!(
        "CASES reach.operation_boundaries max_plus_one_len={} min_minus_one_len={} refusals=6",
        max_plus_one.len(),
        min_minus_one.len()
    );
}

#[test]
fn i128_shore() {
    let one = WideBalanced38::from_i128(1);
    let i_max = WideBalanced38::from_i128(i128::MAX);
    let i_min = WideBalanced38::from_i128(i128::MIN);
    assert_eq!(i_max.checked_to_i128(), Some(i128::MAX));
    assert_eq!(i_min.checked_to_i128(), Some(i128::MIN));
    assert!(WideBalanced38::from_i128(0).is_zero());

    let beyond_max = i_max.try_add(&one).expect("i128::MAX+1 total");
    let beyond_min = i_min.try_sub(&one).expect("i128::MIN-1 total");
    assert_eq!(beyond_max.checked_to_i128(), None);
    assert_eq!(beyond_min.checked_to_i128(), None);

    println!(
        "CASES reach.i128 max_digits={} min_digits={} beyond_max_len={} beyond_min_len={}",
        i_max.len(),
        i_min.len(),
        beyond_max.len(),
        beyond_min.len()
    );
}

#[test]
fn biguint_reach() {
    let digits = vec![19i8; 2 * MAX_OPERAND_DIGITS];
    let oracle = Oracle::from_digits(&digits);
    let big = oracle.to_bigint();
    let round_trip = Oracle::from_bigint(big.clone());
    assert_eq!(round_trip, oracle, "BigUint round-trip");

    let s = BigInt::from(38).pow((2 * MAX_OPERAND_DIGITS) as u32);
    let expected = (BigInt::from(19) * (s - BigInt::from(1))) / BigInt::from(37);
    assert_eq!(big, expected, "8192-digit all-19 value");

    println!(
        "CASES reach.biguint digits={} bits={} decimal_digits={}",
        digits.len(),
        big.bits(),
        big.to_str_radix(10).len()
    );
}

#[test]
fn negative_controls() {
    let width = MAX_OPERAND_DIGITS;
    let max = value(&vec![19i8; width]);
    let min = value(&vec![-18i8; width]);
    let one = WideBalanced38::from_i128(1);

    let mut wrong_max_digits = vec![19i8; width];
    wrong_max_digits[width - 1] = 18;
    let wrong_max = value(&wrong_max_digits);
    assert_ne!(wrong_max, max, "top-digit-18 must not equal max");

    let mut wrong_min_digits = vec![-18i8; width];
    wrong_min_digits[width - 1] = -17;
    let wrong_min = value(&wrong_min_digits);
    assert_ne!(wrong_min, min, "top-digit--17 must not equal min");

    let (_, max_expected) = reach_formula(width);
    let wrong_max_formula = (BigInt::from(20)
        * (BigInt::from(38).pow(width as u32) - BigInt::from(1)))
        / BigInt::from(37);
    assert_ne!(
        wrong_max_formula, max_expected,
        "wrong 20/37 max formula must fail"
    );

    let max_plus_one = max.try_add(&one).expect("max+1");
    assert!(max_plus_one.try_mul(&one).is_err(), "4097 mul must fail");
    assert!(
        max_plus_one.try_div_rem_euclidean(&one).is_err(),
        "4097 div must fail"
    );

    println!("CASES reach.negative_controls = 6");
}
