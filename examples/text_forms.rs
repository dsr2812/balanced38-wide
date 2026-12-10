//! The two text forms: the digit vector and the compact base-38 spelling.

use wide_b38::WideBalanced38;

fn main() {
    let x = WideBalanced38::from_i128(38);
    println!("digits  = {}", x);
    println!("compact = {}", x.to_base38_string().expect("render"));

    let from_compact = WideBalanced38::try_from_base38_str("+10").expect("parse +10");
    assert!(from_compact == x, "compact round-trip failed");

    let from_digits: WideBalanced38 = "[0, 1]".parse().expect("parse [0, 1]");
    assert!(from_digits == x, "digit round-trip failed");

    println!("round-trips: ok");
}
