//! A4 acceptance: deterministic randomised differential tests.
//!
//! Every seed is derived from a documented constant, the operand width and the
//! case index, so any failure is exactly reproducible from its panic message.
//!
//! Seed scheme: `seed_a = BASE ^ (n << 32) ^ (i << 1)`,
//! `seed_b = seed_a ^ 0xA5A5A5A5A5A5A5A5`, where `BASE` is the constant below.

mod support;

use support::{check_add, check_mul, check_sub, random_digits_exact, value};
use wide_b38::WideBalanced38;

const SEED_BASE: u64 = 0x0B38_5EED_0000_0000;

#[test]
fn random_multiplications_match_oracle() {
    let plan: [(usize, usize); 9] = [
        (1, 200),
        (2, 200),
        (24, 100),
        (25, 100),
        (26, 100),
        (100, 60),
        (244, 30),
        (420, 15),
        (811, 10),
    ];
    let mut cases = 0;
    for (n, reps) in plan {
        for i in 0..reps {
            let seed_a = SEED_BASE ^ ((n as u64) << 32) ^ ((i as u64) << 1);
            let seed_b = seed_a ^ 0xA5A5_A5A5_A5A5_A5A5;
            let a = value(&random_digits_exact(n, seed_a));
            let b = value(&random_digits_exact(n, seed_b));
            check_mul(&a, &b).unwrap_or_else(|e| {
                panic!(
                    "mul n={n} i={i} seed_a={seed_a:#018x} seed_b={seed_b:#018x}: {e}"
                )
            });
            cases += 1;
        }
    }
    println!("CASES random.mul = {cases}");
}

#[test]
fn random_additive_operations_match_oracle() {
    let plan: [(usize, usize); 5] = [(26, 40), (100, 30), (244, 20), (420, 10), (811, 5)];
    let mut cases = 0;
    for (n, reps) in plan {
        for i in 0..reps {
            let seed_a = SEED_BASE ^ ((n as u64) << 24) ^ (i as u64);
            let a = value(&random_digits_exact(n, seed_a));
            let b = value(&random_digits_exact(n, seed_a ^ 0x5A5A_5A5A_5A5A_5A5A));
            check_add(&a, &b).unwrap_or_else(|e| panic!("add n={n} i={i}: {e}"));
            check_sub(&a, &b).unwrap_or_else(|e| panic!("sub n={n} i={i}: {e}"));
            cases += 2;
        }
    }
    println!("CASES random.addsub = {cases}");
}

#[test]
fn random_small_values_match_i128() {
    let mut cases = 0;
    for i in 0..5000i128 {
        let a = (i * 7919) % 1_000_003 - 500_001;
        let b = (i * 104_729) % 1_000_033 - 500_016;
        let x = WideBalanced38::from_i128(a);
        let y = WideBalanced38::from_i128(b);
        assert_eq!(
            x.try_mul(&y).unwrap().checked_to_i128(),
            Some(a * b),
            "i={i} a={a} b={b}"
        );
        cases += 1;
    }
    println!("CASES random.small_i128 = {cases}");
}
