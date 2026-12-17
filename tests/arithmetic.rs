//! A1 acceptance: addition, subtraction, negation and their laws.

mod support;

use support::oracle::Oracle;
use support::{all, random_digits_exact, value};
use wide_b38::WideBalanced38;

#[test]
fn add_and_sub_match_i128_small() {
    let mut cases = 0;
    for a in -300i128..=300 {
        for b in -300i128..=300 {
            let x = WideBalanced38::from_i128(a);
            let y = WideBalanced38::from_i128(b);
            assert_eq!(
                x.try_add(&y).unwrap().checked_to_i128(),
                Some(a + b),
                "add at ({a}, {b})"
            );
            assert_eq!(
                x.try_sub(&y).unwrap().checked_to_i128(),
                Some(a - b),
                "sub at ({a}, {b})"
            );
            cases += 2;
        }
    }
    println!("CASES arithmetic.add_sub_i128 = {cases}");
}

#[test]
fn add_and_sub_match_the_oracle_beyond_i128() {
    let mut cases = 0;
    for (n, seed) in [(26usize, 1u64), (100, 2), (244, 3), (420, 4), (811, 5)] {
        let a = value(&random_digits_exact(n, seed));
        let b = value(&random_digits_exact(n, seed + 1000));
        assert_eq!(
            Oracle::from_digits(a.as_digits()).add(&Oracle::from_digits(b.as_digits())),
            Oracle::from_digits(a.try_add(&b).unwrap().as_digits()),
            "add at n={n}"
        );
        assert_eq!(
            Oracle::from_digits(a.as_digits()).sub(&Oracle::from_digits(b.as_digits())),
            Oracle::from_digits(a.try_sub(&b).unwrap().as_digits()),
            "sub at n={n}"
        );
        cases += 2;
    }
    println!("CASES arithmetic.add_sub_oracle = {cases}");
}

#[test]
fn carry_edges() {
    // 19 + 1 = 20 = [-18, 1]
    assert_eq!(
        WideBalanced38::from_i128(19)
            .try_add(&WideBalanced38::from_i128(1))
            .unwrap()
            .as_digits(),
        &[-18, 1]
    );
    // -18 + -1 = -19 = [19, -1]
    assert_eq!(
        WideBalanced38::from_i128(-18)
            .try_add(&WideBalanced38::from_i128(-1))
            .unwrap()
            .as_digits(),
        &[19, -1]
    );
    // A full-width carry chain: 100 max digits + 1.
    let a = value(&all(100, 19));
    let one = WideBalanced38::from_i128(1);
    let sum = a.try_add(&one).unwrap();
    assert_eq!(
        Oracle::from_digits(sum.as_digits()),
        Oracle::from_digits(a.as_digits()).add(&Oracle::from_digits(one.as_digits()))
    );
    // All-19 is the MAXIMAL 100-digit value, so +1 must occupy 101 digits.
    assert_eq!(sum.len(), 101);
    println!("CASES arithmetic.carry_edges = 3");
}

#[test]
fn opposing_pairs_cancel_to_the_void() {
    let mut cases = 0;
    for n in [1usize, 2, 26, 100, 811] {
        let a = value(&random_digits_exact(n, 42 + n as u64));
        let sum = a.try_add(&a.try_neg().unwrap()).unwrap();
        assert!(sum.is_zero(), "n={n}");
        assert!(sum.as_digits().is_empty(), "n={n}");
        cases += 1;
    }
    println!("CASES arithmetic.opposing_pairs = {cases}");
}

#[test]
fn add_is_associative_and_commutative() {
    let mut cases = 0;
    for n in [3usize, 26, 100] {
        for i in 0..5u64 {
            let a = value(&random_digits_exact(n, 100 + i));
            let b = value(&random_digits_exact(n, 200 + i));
            let c = value(&random_digits_exact(n, 300 + i));
            assert_eq!(a.try_add(&b).unwrap(), b.try_add(&a).unwrap());
            assert_eq!(
                a.try_add(&b).unwrap().try_add(&c).unwrap(),
                a.try_add(&b.try_add(&c).unwrap()).unwrap()
            );
            assert_eq!(
                a.try_sub(&b).unwrap(),
                a.try_add(&b.try_neg().unwrap()).unwrap()
            );
            cases += 3;
        }
    }
    println!("CASES arithmetic.add_laws = {cases}");
}
