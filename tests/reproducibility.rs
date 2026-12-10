//! A4 acceptance: reproducibility lock.
//!
//! A fixed set of products is hashed with FNV-1a over the canonical output
//! digits. The digest is a regression baseline produced by this
//! implementation; its *correctness* is established by the oracle tests, and
//! it exists so that a future change, toolchain shift or refactor that alters
//! any output digit is detected immediately.
//!
//! Seeds and widths are fixed and documented.

mod support;

use support::{random_digits_exact, value};

/// FNV-1a over the signed digits, low byte of each `i8`.
fn fnv1a(digits: &[i8], mut h: u64) -> u64 {
    for &d in digits {
        h ^= u64::from(d as u8);
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;

#[test]
fn fixed_product_digest_is_stable() {
    let plan: [(usize, u64, u64); 3] = [(26, 101, 102), (100, 201, 202), (244, 301, 302)];
    let mut h = FNV_OFFSET;
    let mut detail = Vec::new();

    for (n, seed_a, seed_b) in plan {
        let a = value(&random_digits_exact(n, seed_a));
        let b = value(&random_digits_exact(n, seed_b));
        let product = a.try_mul(&b).unwrap();
        assert!(support::canonical_ok(product.as_digits()));
        h = fnv1a(product.as_digits(), h);
        detail.push(format!("n={n}:{}d", product.len()));
    }

    println!(
        "DIGEST fixed products = {h:#018x} ({})",
        detail.join(", ")
    );
    assert_eq!(
        h, 0xe850_7f50_a32d_5f82,
        "product digest changed; outputs are not reproducible"
    );
}
