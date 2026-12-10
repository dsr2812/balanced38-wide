//! Euclidean division in the wide lane: `a = b*q + r`, `0 <= r < |b|`.

use wide_b38::WideBalanced38;

fn main() {
    let a_s = format!("+{}", "9".repeat(60));
    let a = WideBalanced38::try_from_base38_str(&a_s).expect("parse a");
    let b = WideBalanced38::try_from_base38_str("+123456789").expect("parse b");

    let (q, r) = a.try_div_rem_euclidean(&b).expect("divide");

    println!("a = {}", a.to_base38_string().expect("render a"));
    println!("b = {}", b.to_base38_string().expect("render b"));
    println!("q = {}", q.to_base38_string().expect("render q"));
    println!("r = {}", r.to_base38_string().expect("render r"));

    let check = b.try_mul(&q).expect("multiply").try_add(&r).expect("add");
    assert!(check == a, "b*q + r != a");
    println!("a = b*q + r: ok");
}
