//! Shared test support: deterministic generators, canonicality checks and
//! differential comparison against the independent BigUint oracle.
//!
//! Test-only. Nothing here is part of the production lane.

#![allow(dead_code)]

pub mod oracle;

use oracle::{BigInt, Oracle, Sign};
use wide_b38::{
    Classification, CompositeEvidence, IneligibleReason, PrimeEvidence, WideBalanced38,
    WitnessSetId, DIGIT_MAX, DIGIT_MIN,
};

/// splitmix64 — tiny, deterministic, no dependencies.
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform digit in `[-18, 19]`.
    pub fn digit(&mut self) -> i8 {
        (self.next_u64() % 38) as i8 + DIGIT_MIN
    }
}

pub fn all(len: usize, d: i8) -> Vec<i8> {
    vec![d; len]
}

pub fn alternating(len: usize) -> Vec<i8> {
    (0..len)
        .map(|i| if i % 2 == 0 { DIGIT_MAX } else { DIGIT_MIN })
        .collect()
}

/// Mostly-zero pattern with gates at the top and every seventh place.
pub fn sparse(len: usize) -> Vec<i8> {
    (0..len)
        .map(|i| {
            if i + 1 == len || i % 7 == 0 {
                DIGIT_MAX
            } else {
                0
            }
        })
        .collect()
}

pub fn random_digits(len: usize, seed: u64) -> Vec<i8> {
    let mut rng = Rng::new(seed);
    (0..len).map(|_| rng.digit()).collect()
}

/// Random digits with a guaranteed non-zero top digit, so the value has
/// exactly `len` digits.
pub fn random_digits_exact(len: usize, seed: u64) -> Vec<i8> {
    let mut d = random_digits(len, seed);
    if let Some(last) = d.last_mut() {
        if *last == 0 {
            *last = 1;
        }
    }
    d
}

pub fn value(digits: &[i8]) -> WideBalanced38 {
    WideBalanced38::try_from_digits(digits.to_vec()).expect("test digits must be valid")
}

/// `2^k` built natively by repeated doubling. Uses only native addition.
pub fn pow2(k: usize) -> WideBalanced38 {
    let mut x = WideBalanced38::from_i128(1);
    for _ in 0..k {
        x = x.try_add(&x).expect("doubling must fit");
    }
    x
}

/// Canonical iff every digit is in range and there is no trailing zero.
pub fn canonical_ok(digits: &[i8]) -> bool {
    digits
        .iter()
        .all(|&d| (DIGIT_MIN..=DIGIT_MAX).contains(&d))
        && digits.last() != Some(&0)
}

pub fn brief(decimal: &str) -> String {
    if decimal.len() <= 48 {
        decimal.to_string()
    } else {
        format!("{}…{}", &decimal[..24], &decimal[decimal.len() - 12..])
    }
}

/// Compare a *raw* digit slice returned by the native lane against the
/// independent oracle. Canonicality is checked before the value, so a
/// non-canonical output is caught even when its value happens to be right.
pub fn check_mul_raw(
    a: &WideBalanced38,
    b: &WideBalanced38,
    raw: &[i8],
) -> Result<(), String> {
    if !canonical_ok(raw) {
        return Err(format!(
            "non-canonical output: len={}, last={:?}",
            raw.len(),
            raw.last()
        ));
    }
    let max_len = a.len() + b.len();
    if raw.len() > max_len {
        return Err(format!("output too long: {} > {max_len}", raw.len()));
    }
    let expected = Oracle::from_digits(a.as_digits()).mul(&Oracle::from_digits(b.as_digits()));
    let got = Oracle::from_digits(raw);
    if got != expected {
        return Err(format!(
            "value mismatch: native {} digits [{}], expected {} digits [{}]",
            raw.len(),
            brief(&got.to_decimal()),
            expected.mag.to_string().len(),
            brief(&expected.to_decimal())
        ));
    }
    Ok(())
}

pub fn check_mul(a: &WideBalanced38, b: &WideBalanced38) -> Result<(), String> {
    let product = a.try_mul(b).map_err(|e| format!("try_mul error: {e}"))?;
    check_mul_raw(a, b, product.as_digits())
}

pub fn check_add(a: &WideBalanced38, b: &WideBalanced38) -> Result<(), String> {
    let sum = a.try_add(b).map_err(|e| format!("try_add error: {e}"))?;
    if !canonical_ok(sum.as_digits()) {
        return Err("non-canonical sum".to_string());
    }
    let expected = Oracle::from_digits(a.as_digits()).add(&Oracle::from_digits(b.as_digits()));
    if Oracle::from_digits(sum.as_digits()) != expected {
        return Err(format!(
            "sum mismatch: native {}, expected {}",
            brief(&Oracle::from_digits(sum.as_digits()).to_decimal()),
            brief(&expected.to_decimal())
        ));
    }
    Ok(())
}

pub fn check_sub(a: &WideBalanced38, b: &WideBalanced38) -> Result<(), String> {
    let diff = a.try_sub(b).map_err(|e| format!("try_sub error: {e}"))?;
    if !canonical_ok(diff.as_digits()) {
        return Err("non-canonical difference".to_string());
    }
    let expected = Oracle::from_digits(a.as_digits()).sub(&Oracle::from_digits(b.as_digits()));
    if Oracle::from_digits(diff.as_digits()) != expected {
        return Err(format!(
            "difference mismatch: native {}, expected {}",
            brief(&Oracle::from_digits(diff.as_digits()).to_decimal()),
            brief(&expected.to_decimal())
        ));
    }
    Ok(())
}

/// Full Euclidean division check: native call, canonicality, oracle equality,
/// independent reconstruction and remainder band.
pub fn check_div_rem(a: &WideBalanced38, b: &WideBalanced38) -> Result<(), String> {
    if b.is_zero() {
        return Err("check_div_rem requires a nonzero divisor".to_string());
    }
    let (q, r) = a
        .try_div_rem_euclidean(b)
        .map_err(|e| format!("try_div_rem_euclidean error: {e}"))?;
    check_div_rem_digits(a, b, q.as_digits(), r.as_digits())
}

/// Check a *raw* quotient/remainder digit pair. Canonicality is checked before
/// value comparison, so a trailing gap is caught even when the value is right.
pub fn check_div_rem_digits(
    a: &WideBalanced38,
    b: &WideBalanced38,
    q_digits: &[i8],
    r_digits: &[i8],
) -> Result<(), String> {
    if b.is_zero() {
        return Err("check_div_rem_digits requires a nonzero divisor".to_string());
    }
    if !canonical_ok(q_digits) {
        return Err(format!(
            "non-canonical quotient: len={}, last={:?}",
            q_digits.len(),
            q_digits.last()
        ));
    }
    if !canonical_ok(r_digits) {
        return Err(format!(
            "non-canonical remainder: len={}, last={:?}",
            r_digits.len(),
            r_digits.last()
        ));
    }

    let dividend = Oracle::from_digits(a.as_digits());
    let divisor = Oracle::from_digits(b.as_digits());
    let (expected_q, expected_r) =
        Oracle::div_rem_euclidean(&dividend, &divisor)
            .ok_or_else(|| "oracle refused a zero divisor".to_string())?;

    let native_q = Oracle::from_digits(q_digits);
    let native_r = Oracle::from_digits(r_digits);

    if native_q != expected_q {
        return Err(format!(
            "quotient mismatch: native {}, oracle {}",
            brief(&native_q.to_decimal()),
            brief(&expected_q.to_decimal())
        ));
    }
    if native_r != expected_r {
        return Err(format!(
            "remainder mismatch: native {}, oracle {}",
            brief(&native_r.to_decimal()),
            brief(&expected_r.to_decimal())
        ));
    }

    // Independent BigInt reconstruction and remainder band.
    let big_a = dividend.to_bigint();
    let big_b = divisor.to_bigint();
    let big_q = expected_q.to_bigint();
    let big_r = expected_r.to_bigint();
    let reconstructed = &big_b * &big_q + &big_r;
    if big_a != reconstructed {
        return Err("reconstruction a = b*q + r failed".to_string());
    }
    if big_r.sign() == Sign::Minus {
        return Err("remainder is negative".to_string());
    }
    let abs_b = if big_b.sign() == Sign::Minus {
        -big_b
    } else {
        big_b
    };
    if big_r >= abs_b {
        return Err("remainder is not less than |divisor|".to_string());
    }
    Ok(())
}

/// Compare a raw modular result against the BigInt oracle, checking exact
/// value, canonical digits, nonnegativity and the modulus bound.
pub fn check_mod_result(
    actual: &[i8],
    expected: &Oracle,
    modulus: &Oracle,
    label: &str,
) -> Result<(), String> {
    if !canonical_ok(actual) {
        return Err(format!(
            "{label}: non-canonical output: len={}, last={:?}",
            actual.len(),
            actual.last()
        ));
    }
    let got = Oracle::from_digits(actual);
    if &got != expected {
        return Err(format!(
            "{label}: value mismatch: native {}, oracle {}",
            brief(&got.to_decimal()),
            brief(&expected.to_decimal())
        ));
    }

    let r = got.to_bigint();
    if r.sign() == Sign::Minus {
        return Err(format!("{label}: negative result"));
    }
    let m = modulus.to_bigint();
    let m_abs = if m.sign() == Sign::Minus { -m } else { m };
    if r >= m_abs {
        return Err(format!("{label}: result is not less than |modulus|"));
    }
    Ok(())
}

/// Full reduction check, including `a = m*q + r` reconstruction.
pub fn check_rem_euclidean(
    a: &WideBalanced38,
    modulus: &WideBalanced38,
) -> Result<(), String> {
    let oa = Oracle::from_digits(a.as_digits());
    let om = Oracle::from_digits(modulus.as_digits());
    let expected = Oracle::rem_euclidean(&oa, &om)
        .ok_or_else(|| "rem: zero modulus".to_string())?;
    let native = a
        .try_rem_euclidean(modulus)
        .map_err(|e| format!("try_rem_euclidean error: {e}"))?;
    check_mod_result(native.as_digits(), &expected, &om, "rem")?;

    let (q, r) = Oracle::div_rem_euclidean(&oa, &om)
        .ok_or_else(|| "rem: zero modulus in oracle division".to_string())?;
    if r != expected {
        return Err("rem: oracle division remainder disagrees with rem_euclidean".into());
    }
    let om_big = om.to_bigint();
    let oa_big = oa.to_bigint();
    let q_big = q.to_bigint();
    let r_big = expected.to_bigint();
    let reconstructed = &om_big * &q_big + &r_big;
    if reconstructed != oa_big {
        return Err("rem: reconstruction a = m*q + r failed".to_string());
    }
    Ok(())
}

pub fn check_add_mod(
    a: &WideBalanced38,
    b: &WideBalanced38,
    modulus: &WideBalanced38,
) -> Result<(), String> {
    let oa = Oracle::from_digits(a.as_digits());
    let ob = Oracle::from_digits(b.as_digits());
    let om = Oracle::from_digits(modulus.as_digits());
    let expected = Oracle::add_mod(&oa, &ob, &om)
        .ok_or_else(|| "add_mod: zero modulus".to_string())?;
    let native = a
        .try_add_mod(b, modulus)
        .map_err(|e| format!("try_add_mod error: {e}"))?;
    check_mod_result(native.as_digits(), &expected, &om, "add_mod")
}

pub fn check_sub_mod(
    a: &WideBalanced38,
    b: &WideBalanced38,
    modulus: &WideBalanced38,
) -> Result<(), String> {
    let oa = Oracle::from_digits(a.as_digits());
    let ob = Oracle::from_digits(b.as_digits());
    let om = Oracle::from_digits(modulus.as_digits());
    let expected = Oracle::sub_mod(&oa, &ob, &om)
        .ok_or_else(|| "sub_mod: zero modulus".to_string())?;
    let native = a
        .try_sub_mod(b, modulus)
        .map_err(|e| format!("try_sub_mod error: {e}"))?;
    check_mod_result(native.as_digits(), &expected, &om, "sub_mod")
}

pub fn check_mul_mod(
    a: &WideBalanced38,
    b: &WideBalanced38,
    modulus: &WideBalanced38,
) -> Result<(), String> {
    let oa = Oracle::from_digits(a.as_digits());
    let ob = Oracle::from_digits(b.as_digits());
    let om = Oracle::from_digits(modulus.as_digits());
    let expected = Oracle::mul_mod(&oa, &ob, &om)
        .ok_or_else(|| "mul_mod: zero modulus".to_string())?;
    let native = a
        .try_mul_mod(b, modulus)
        .map_err(|e| format!("try_mul_mod error: {e}"))?;
    check_mod_result(native.as_digits(), &expected, &om, "mul_mod")
}

/// Full modular-exponentiation check against the independent BigInt oracle.
pub fn check_pow_mod(
    base: &WideBalanced38,
    exponent: &WideBalanced38,
    modulus: &WideBalanced38,
) -> Result<(), String> {
    let ob = Oracle::from_digits(base.as_digits());
    let oe = Oracle::from_digits(exponent.as_digits());
    let om = Oracle::from_digits(modulus.as_digits());
    let expected = Oracle::pow_mod(&ob, &oe, &om)
        .ok_or_else(|| "pow_mod: zero modulus or negative exponent".to_string())?;
    let native = base
        .try_pow_mod(exponent, modulus)
        .map_err(|e| format!("try_pow_mod error: {e}"))?;
    check_mod_result(native.as_digits(), &expected, &om, "pow_mod")
}

/// The fixed witness set used by the A9.1 classifier.
pub const FIXED_WITNESSES: [u8; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];

/// Sorenson–Webster 2017, Theorem 1.1: the smallest strong pseudoprime to
/// the first twelve prime bases. Defined locally (not imported from the
/// crate) so the validator cannot validate the crate against itself.
pub const PSI12_TWELVE: u128 = 318_665_857_834_031_151_167_461;

/// The small odd primes used by the prefilter.
pub const SMALL_FILTER: [u8; 11] = [3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];

fn expected_largest_tested(value: &BigInt) -> Option<u8> {
    let mut largest = None;
    for prime in SMALL_FILTER {
        let square = BigInt::from(prime) * BigInt::from(prime);
        if square > *value {
            break;
        }
        largest = Some(prime);
    }
    largest
}

/// Validate a primality proof independently of the classifier.
///
/// The evidence is checked against the candidate and against BigInt trial
/// division. A fabricated record is rejected here even though it is a
/// perfectly legal value of a public type.
pub fn validate_prime_evidence(
    n: &WideBalanced38,
    evidence: &PrimeEvidence,
) -> Result<(), String> {
    let oracle_n = Oracle::from_digits(n.as_digits());
    let value = oracle_n.to_bigint();
    match evidence {
        PrimeEvidence::ExactSmallPrime => {
            if value != BigInt::from(2) {
                return Err(format!(
                    "ExactSmallPrime claimed for {}",
                    brief(&value.to_string())
                ));
            }
        }
        PrimeEvidence::CompleteTrialDivision { largest_tested } => {
            if value < BigInt::from(3) || value >= BigInt::from(1369) {
                return Err("CompleteTrialDivision claimed outside [3, 1369)".to_string());
            }
            if !Oracle::is_prime_by_trial_division(&oracle_n) {
                return Err(format!(
                    "CompleteTrialDivision claimed for the composite {}",
                    brief(&value.to_string())
                ));
            }
            let expected = expected_largest_tested(&value);
            if *largest_tested != expected {
                return Err(format!(
                    "largest_tested {largest_tested:?} != expected {expected:?} for {}",
                    brief(&value.to_string())
                ));
            }
        }
        PrimeEvidence::TwelveWitnessBound {
            witness_set,
            witnesses,
            decomposition_s,
        } => {
            if !matches!(witness_set, WitnessSetId::FixedFirstTwelvePrimes) {
                return Err(format!("unexpected witness set {witness_set:?}"));
            }
            if *witnesses != FIXED_WITNESSES {
                return Err("TwelveWitnessBound witness list does not match".to_string());
            }
            if value < BigInt::from(1369) || value >= BigInt::from(PSI12_TWELVE) {
                return Err(format!(
                    "TwelveWitnessBound claimed outside [1369, psi12): {}",
                    brief(&value.to_string())
                ));
            }
            if &value % BigInt::from(2u32) == BigInt::from(0u32) {
                return Err("TwelveWitnessBound claimed for an even candidate".to_string());
            }
            let witnesses_u32: [u32; 12] =
                std::array::from_fn(|i| u32::from(witnesses[i]));
            let report = Oracle::miller_rabin(&oracle_n, &witnesses_u32)
                .ok_or_else(|| "TwelveWitnessBound: no Miller-Rabin report".to_string())?;
            if !report.all_pass() {
                return Err(format!(
                    "TwelveWitnessBound: a witness failed for {}",
                    brief(&value.to_string())
                ));
            }
            if report.s != *decomposition_s {
                return Err(format!(
                    "TwelveWitnessBound: decomposition_s {decomposition_s} != {}",
                    report.s
                ));
            }
        }
    }
    Ok(())
}

/// Validate a compositeness certificate independently of the classifier.
pub fn validate_composite_evidence(
    n: &WideBalanced38,
    evidence: &CompositeEvidence,
) -> Result<(), String> {
    let oracle_n = Oracle::from_digits(n.as_digits());
    let value = oracle_n.to_bigint();
    if value < BigInt::from(3) {
        return Err("composite evidence for a value below three".to_string());
    }
    match evidence {
        CompositeEvidence::SmallFactor { factor } => {
            if *factor != 2 && !SMALL_FILTER.contains(factor) {
                return Err(format!("factor {factor} is not in the filter set"));
            }
            let divisor = BigInt::from(*factor);
            if (&value % &divisor) != BigInt::from(0) {
                return Err(format!("{factor} does not divide the candidate"));
            }
            if divisor == value {
                return Err("factor equals the candidate".to_string());
            }
        }
        CompositeEvidence::StrongWitness { base, squarings } => {
            let trace = Oracle::witness_trace(&oracle_n, u32::from(*base))
                .ok_or_else(|| "witness trace unavailable".to_string())?;
            if trace.passes() {
                return Err(format!(
                    "base {base} passes but was claimed as a strong witness"
                ));
            }
            if trace.kind != oracle::WitnessKind::Exhausted {
                return Err("strong-witness claim does not match the oracle kind".to_string());
            }
            if trace.squarings != *squarings {
                return Err(format!(
                    "squarings {squarings} != oracle {} for base {base}",
                    trace.squarings
                ));
            }
        }
        CompositeEvidence::NontrivialSqrtOfOne { base, squarings } => {
            let trace = Oracle::witness_trace(&oracle_n, u32::from(*base))
                .ok_or_else(|| "witness trace unavailable".to_string())?;
            match trace.kind {
                oracle::WitnessKind::HitOne(index) if index == *squarings => {}
                _ => {
                    return Err(format!(
                        "base {base} is not a nontrivial square root of one at index {squarings}"
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Full primality check: classification, evidence, and independent oracle.
pub fn check_primality(n: &WideBalanced38) -> Result<(), String> {
    let native = n
        .try_primality()
        .map_err(|error| format!("try_primality error: {error}"))?;
    let oracle_n = Oracle::from_digits(n.as_digits());
    let value = oracle_n.to_bigint();

    match native.classification() {
        Classification::Ineligible => {
            if value >= BigInt::from(2) {
                return Err(format!("ineligible for {}", brief(&value.to_string())));
            }
            let expected = if value < BigInt::from(0) {
                IneligibleReason::Negative
            } else {
                IneligibleReason::BelowTwo
            };
            if native.ineligible() != Some(expected) {
                return Err(format!(
                    "wrong ineligible reason: {:?}",
                    native.ineligible()
                ));
            }
        }
        Classification::ProvenPrime => {
            let evidence = native.proven().ok_or("ProvenPrime without evidence")?;
            validate_prime_evidence(n, evidence)?;
        }
        Classification::Composite => {
            let evidence = native.composite().ok_or("Composite without evidence")?;
            validate_composite_evidence(n, evidence)?;
            if value < BigInt::from(100_000) && Oracle::is_prime_by_trial_division(&oracle_n) {
                return Err(format!(
                    "composite claimed for the prime {}",
                    brief(&value.to_string())
                ));
            }
        }
        Classification::ProbablePrime => {
            let evidence = native
                .probable()
                .ok_or("ProbablePrime without evidence")?;
            if evidence.witnesses != FIXED_WITNESSES {
                return Err("probable-prime witness list is not the fixed set".to_string());
            }
            if evidence.rounds != 12 {
                return Err(format!("probable-prime rounds {} != 12", evidence.rounds));
            }
            if evidence.witness_set != WitnessSetId::FixedFirstTwelvePrimes {
                return Err("probable-prime witness-set identifier mismatch".to_string());
            }
            let witnesses: [u32; 12] = FIXED_WITNESSES.map(u32::from);
            let report = Oracle::miller_rabin(&oracle_n, &witnesses)
                .ok_or_else(|| "oracle Miller-Rabin unavailable".to_string())?;
            if let Some(failure) = report.first_failure() {
                return Err(format!(
                    "oracle finds the candidate composite at base {}",
                    failure.base
                ));
            }
            if report.s != evidence.decomposition_s {
                return Err(format!(
                    "decomposition s {} != oracle {}",
                    evidence.decomposition_s, report.s
                ));
            }
        }
        Classification::Inconclusive => {
            let report = native
                .inconclusive()
                .ok_or("Inconclusive without a report")?;
            if report.requested_rounds != 12 {
                return Err(format!(
                    "inconclusive requested {} rounds, not 12",
                    report.requested_rounds
                ));
            }
            if report.completed_rounds >= 12 {
                return Err("inconclusive after all twelve rounds".to_string());
            }
            if report.work_spent > report.work_limit {
                return Err(format!(
                    "work spent {} exceeds the limit {}",
                    report.work_spent, report.work_limit
                ));
            }
            for (index, &base) in FIXED_WITNESSES.iter().enumerate() {
                if index as u32 >= report.completed_rounds {
                    break;
                }
                let trace = Oracle::witness_trace(&oracle_n, u32::from(base))
                    .ok_or_else(|| "witness trace unavailable".to_string())?;
                if !trace.passes() {
                    return Err(format!(
                        "inconclusive run missed a composite at base {base}"
                    ));
                }
            }
        }
        _ => return Err("unknown classification".to_string()),
    }
    Ok(())
}

