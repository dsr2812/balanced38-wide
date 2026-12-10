//! Multiply two wide balanced base-38 numbers.
//!
//! The operands are longer than an i128 can hold; the product is computed by
//! the native wide lane.

use wide_b38::WideBalanced38;

fn main() {
    let a_s = format!("+{}", "9".repeat(100));
    let b_s = format!("+{}", "7".repeat(80));
    let a = WideBalanced38::try_from_base38_str(&a_s).expect("parse a");
    let b = WideBalanced38::try_from_base38_str(&b_s).expect("parse b");
    let product = a.try_mul(&b).expect("multiply");

    println!("a       = {}", a.to_base38_string().expect("render a"));
    println!("b       = {}", b.to_base38_string().expect("render b"));
    println!("a * b   = {}", product.to_base38_string().expect("render product"));
}
