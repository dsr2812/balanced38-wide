//! A9.1 acceptance: native Miller–Rabin primality classification, checked
//! against the independent BigUint oracle.

mod support;

use support::oracle::{BigInt, Oracle};
use support::{
    check_primality, random_digits_exact, validate_composite_evidence, value,
    FIXED_WITNESSES, SMALL_FILTER,
};
use wide_b38::{
    ArithmeticError, Classification, CompositeEvidence, PrimeEvidence, WideBalanced38,
    MAX_OPERAND_DIGITS,
};

fn w(value: i128) -> WideBalanced38 {
    WideBalanced38::from_i128(value)
}

/// A random candidate of exactly `len` digits that is odd and not divisible by
/// any filter prime, so it reaches the witness branch.
fn survivor(len: usize, mut seed: u64) -> WideBalanced38 {
    loop {
        let candidate = value(&random_digits_exact(len, seed))
            .try_abs()
            .expect("absolute value");
        seed += 1;
        if candidate.try_rem_euclidean(&w(2)).unwrap().is_zero() {
            continue;
        }
        let mut clean = true;
        for prime in SMALL_FILTER {
            if candidate
                .try_rem_euclidean(&w(i128::from(prime)))
                .unwrap()
                .is_zero()
            {
                clean = false;
                break;
            }
        }
        if clean {
            return candidate;
        }
    }
}

/// Replace the least significant digit, preserving the canonical length.
fn with_low_digit(digits: &[i8], low: i8) -> WideBalanced38 {
    let mut copy = digits.to_vec();
    copy[0] = low;
    value(&copy)
}

/// `prime` times a filter-clean factor, of exactly `len` digits.
///
/// The factor is already odd and free of the filter primes, so the product is
/// caught by `prime` and by no earlier filter entry.
fn multiple_of(prime: u32, len: usize, seed: u64) -> WideBalanced38 {
    let position = SMALL_FILTER
        .iter()
        .position(|&candidate| u32::from(candidate) == prime)
        .expect("prime must be in the filter list");
    let mut seed = seed;
    loop {
        let factor = survivor(len - 1, seed);
        seed += 1;
        let candidate = factor.try_mul(&w(i128::from(prime))).unwrap();
        if candidate.len() != len {
            continue;
        }
        let earlier_clean = SMALL_FILTER[..position].iter().all(|&earlier| {
            !candidate
                .try_rem_euclidean(&w(i128::from(earlier)))
                .unwrap()
                .is_zero()
        });
        if earlier_clean {
            return candidate;
        }
        if seed > 90_000 {
            panic!("no {len}-digit multiple of {prime} found");
        }
    }
}

// ---------------------------------------------------------------- boundaries

#[test]
fn small_boundary_values() {
    let two = w(2).try_primality().unwrap();
    assert_eq!(two.classification(), Classification::ProvenPrime);
    assert_eq!(
        two.proven(),
        Some(&PrimeEvidence::ExactSmallPrime),
        "2 must use the exact small-prime case"
    );

    for n in [3i128, 5, 7] {
        let result = w(n).try_primality().unwrap();
        assert_eq!(result.classification(), Classification::ProvenPrime, "{n}");
        assert_eq!(
            result.proven(),
            Some(&PrimeEvidence::CompleteTrialDivision {
                largest_tested: None
            }),
            "{n} needed no division"
        );
    }

    assert_eq!(w(9).try_primality().unwrap().factor(), Some(3));
    assert_eq!(w(25).try_primality().unwrap().factor(), Some(5));

    for (n, largest) in [(11i128, 3u8), (23, 3), (29, 5), (31, 5)] {
        let result = w(n).try_primality().unwrap();
        assert_eq!(result.classification(), Classification::ProvenPrime, "{n}");
        assert_eq!(
            result.proven(),
            Some(&PrimeEvidence::CompleteTrialDivision {
                largest_tested: Some(largest)
            }),
            "{n}"
        );
    }

    let mut cases = 0;
    for n in [
        -5i128, -1, 0, 1, 2, 3, 4, 5, 9, 11, 23, 25, 29, 31, 49, 97, 137, 1361,
    ] {
        check_primality(&w(n)).unwrap();
        cases += 1;
    }
    println!("CASES primality.small_boundary = {cases}");
}

#[test]
fn trial_division_boundary() {
    let result = w(1367).try_primality().unwrap();
    assert_eq!(result.classification(), Classification::ProvenPrime);
    assert_eq!(
        result.proven(),
        Some(&PrimeEvidence::CompleteTrialDivision {
            largest_tested: Some(31)
        }),
        "1367 is the largest candidate certified by complete trial division"
    );

    let result = w(1368).try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert_eq!(result.factor(), Some(2), "1368 is even");

    let result = w(1369).try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert_eq!(result.factor(), Some(37), "1369 = 37^2");

    let result = w(1370).try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert_eq!(result.factor(), Some(2));

    // 1373 is prime, above the trial-division threshold and below psi12:
    // the twelve-witness published bound proves it.
    let result = w(1373).try_primality().unwrap();
    assert_eq!(result.classification(), Classification::ProvenPrime);
    assert!(matches!(
        result.proven(),
        Some(PrimeEvidence::TwelveWitnessBound { .. })
    ));

    for n in [1367i128, 1368, 1369, 1370, 1371, 1373, 1399] {
        check_primality(&w(n)).unwrap();
    }
    println!("CASES primality.boundary = 7");
}

#[test]
fn filter_catches_2047_by_23() {
    let result = w(2047).try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert_eq!(result.factor(), Some(23));
    assert!(
        result.witness().is_none(),
        "2047 must be caught by the filter, not by a witness"
    );
    check_primality(&w(2047)).unwrap();
}

#[test]
fn exhaustive_small_candidates() {
    let mut cases = 0u64;
    for n in 0i128..=2000 {
        check_primality(&w(n)).unwrap_or_else(|error| panic!("n = {n}: {error}"));
        cases += 1;
    }
    println!("CASES primality.exhaustive_0_2000 = {cases}");
}

#[test]
fn negative_and_below_two() {
    for n in [-1i128, -2, -37, -1369, -1_000_003] {
        let result = w(n).try_primality().unwrap();
        assert_eq!(result.classification(), Classification::Ineligible, "{n}");
        assert_eq!(
            result.ineligible(),
            Some(wide_b38::IneligibleReason::Negative),
            "{n}"
        );
        assert!(result.composite().is_none());
    }
    for n in [0i128, 1] {
        let result = w(n).try_primality().unwrap();
        assert_eq!(
            result.ineligible(),
            Some(wide_b38::IneligibleReason::BelowTwo),
            "{n}"
        );
    }

    let digits = random_digits_exact(300, 70_001);
    let wide_negative = value(&digits).try_abs().unwrap().try_neg().unwrap();
    let result = wide_negative.try_primality().unwrap();
    assert_eq!(result.ineligible(), Some(wide_b38::IneligibleReason::Negative));

    println!("CASES primality.negative = 8");
}

#[test]
fn policy_and_over_width() {
    let over = value(&random_digits_exact(MAX_OPERAND_DIGITS + 1, 71_001));
    let over_8192 = value(&random_digits_exact(2 * MAX_OPERAND_DIGITS, 71_002));

    assert_eq!(
        over.try_primality(),
        Err(ArithmeticError::OperandTooLong {
            digits: MAX_OPERAND_DIGITS + 1,
            limit: MAX_OPERAND_DIGITS,
        })
    );
    assert_eq!(
        over_8192.try_primality(),
        Err(ArithmeticError::OperandTooLong {
            digits: 2 * MAX_OPERAND_DIGITS,
            limit: MAX_OPERAND_DIGITS,
        })
    );

    // Width is checked before the sign.
    let negative_over = over.try_abs().unwrap().try_neg().unwrap();
    assert_eq!(
        negative_over.try_primality(),
        Err(ArithmeticError::OperandTooLong {
            digits: MAX_OPERAND_DIGITS + 1,
            limit: MAX_OPERAND_DIGITS,
        })
    );

    // Exactly 4096 digits is accepted (cheap exit).
    let digits = random_digits_exact(MAX_OPERAND_DIGITS, 71_003);
    let even = with_low_digit(&digits, 0);
    assert_eq!(even.len(), MAX_OPERAND_DIGITS);
    assert!(even.try_primality().is_ok());

    println!("CASES primality.policy = 4");
}

// ------------------------------------------------------------- wide inputs

#[test]
fn wide_cheap_exits() {
    let digits = random_digits_exact(MAX_OPERAND_DIGITS, 72_001);

    let even = with_low_digit(&digits, 0);
    let result = even.try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert_eq!(result.factor(), Some(2));

    let by_three = multiple_of(3, MAX_OPERAND_DIGITS, 72_100);
    let result = by_three.try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert_eq!(result.factor(), Some(3));

    let by_thirty_seven = multiple_of(37, MAX_OPERAND_DIGITS, 72_200);
    let result = by_thirty_seven.try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert_eq!(result.factor(), Some(37));

    println!("CASES primality.wide_cheap = 3");
}

#[test]
fn wide_survivor_is_inconclusive() {
    let candidate = survivor(MAX_OPERAND_DIGITS, 73_001);
    let result = candidate.try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Inconclusive);
    assert!(!result.is_probable_prime(), "an incomplete run is never probable prime");

    let report = result.inconclusive().unwrap();
    assert_eq!(report.requested_rounds, 12);
    assert_eq!(report.completed_rounds, 0);
    assert_eq!(report.partial_squarings, 0);
    assert!(report.work_spent <= report.work_limit);
    // Corrected prologue accounting: the whole filter (11 primes x 7 digit
    // multiplies per digit) plus seven per completed halving.
    let width = u64::try_from(MAX_OPERAND_DIGITS).unwrap();
    let halves = u64::from(report.decomposition_s);
    assert_eq!(
        report.work_spent,
        77 * width + 7 * width * halves,
        "filter and each halving must be charged before execution"
    );
    assert_eq!(report.reason, wide_b38::InconclusiveReason::WorkBudgetExhausted);
    assert_eq!(
        report.witness_set,
        wide_b38::WitnessSetId::FixedFirstTwelvePrimes
    );

    // Reproducible: the same input and policy give the same report.
    let again = candidate.try_primality().unwrap();
    assert_eq!(result, again);

    check_primality(&candidate).unwrap();
    println!(
        "CASES primality.wide_survivor = 1 (completed {}, spent {}, limit {})",
        report.completed_rounds, report.work_spent, report.work_limit
    );
}

#[test]
fn budget_is_deterministic() {
    let candidate = survivor(420, 74_001);
    let first = candidate.try_primality().unwrap();
    assert_eq!(first.classification(), Classification::Inconclusive);
    let report = first.inconclusive().unwrap();
    assert!(report.completed_rounds < 12);
    assert_eq!(report.work_limit, 2_000_000_000);
    assert!(report.work_spent <= report.work_limit);
    let width = 420u64;
    let halves = u64::from(report.decomposition_s);
    assert_eq!(
        report.work_spent,
        77 * width + 7 * width * halves,
        "same accounting at 420 digits"
    );

    let second = candidate.try_primality().unwrap();
    assert_eq!(first, second, "identical input and policy must agree");
    assert_eq!(
        first.inconclusive().unwrap().work_spent,
        second.inconclusive().unwrap().work_spent
    );

    check_primality(&candidate).unwrap();
    println!(
        "CASES primality.budget = 1 (completed {}, partial {}, spent {})",
        report.completed_rounds, report.partial_squarings, report.work_spent
    );
}

#[test]
fn composite_found_before_the_budget() {
    let mut seed = 75_000u64;
    let candidate = loop {
        let a = survivor(30, seed);
        let b = survivor(31, seed + 1);
        seed += 2;
        let product = a.try_mul(&b).unwrap();
        if product.try_rem_euclidean(&w(2)).unwrap().is_zero() {
            continue;
        }
        let clean = SMALL_FILTER.iter().all(|&prime| {
            !product
                .try_rem_euclidean(&w(i128::from(prime)))
                .unwrap()
                .is_zero()
        });
        if clean {
            break product;
        }
        if seed > 75_400 {
            panic!("no filter-clean product found");
        }
    };

    let result = candidate.try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert!(
        result.factor().is_none(),
        "the certificate must come from the witness chain, not the filter"
    );
    assert!(result.witness().is_some());
    let rounds = result.rounds_attempted().unwrap();
    assert!((1..=12).contains(&rounds), "rounds attempted = {rounds}");

    check_primality(&candidate).unwrap();
    println!("CASES primality.early_composite = 1 (rounds {rounds})");
}

// ---------------------------------------------------------------- fixture

#[test]
fn verified_pseudoprime_fixture() {
    // Verified in A9.0-R1: composite, passes all twelve fixed bases, fails 41.
    let digits = [9i8, 12, -1, -11, -16, -16, -14, -4, 18, -18, -12, -16, 1, 13, -14, 1];
    let candidate = value(&digits);
    assert_eq!(
        candidate,
        WideBalanced38::from_i128(318_665_857_834_031_151_167_461),
        "fixture digits must reconstruct the verified value"
    );
    assert_eq!(candidate.len(), 16);

    let result = candidate.try_primality().unwrap();
    assert_eq!(
        result.classification(),
        Classification::ProbablePrime,
        "the fixture passes all twelve fixed bases"
    );
    assert!(
        !result.is_proven_prime(),
        "a twelve-base pass is never a proof of primality"
    );
    // Charged work: prologue 77*16 + 7*16*2 = 1,456; twelve pows of
    // (36 + 8*14) * 15 * 16^2 = 568,320 each; five squarings of 3,840.
    assert_eq!(result.work_spent(), Some(6_840_496));

    let record = result.probable().unwrap();
    assert_eq!(record.rounds, 12);
    assert_eq!(record.decomposition_s, 2);
    assert_eq!(record.witnesses, FIXED_WITNESSES);
    assert_eq!(
        record.witness_set,
        wide_b38::WitnessSetId::FixedFirstTwelvePrimes
    );

    // Independent confirmation: all twelve bases pass, base 41 fails, and the
    // value factorises as verified in A9.0-R1.
    let oracle_n = Oracle::from_digits(candidate.as_digits());
    for &base in &FIXED_WITNESSES {
        let trace = Oracle::witness_trace(&oracle_n, u32::from(base)).unwrap();
        assert!(trace.passes(), "base {base} must pass");
    }
    assert!(
        !Oracle::witness_trace(&oracle_n, 41).unwrap().passes(),
        "base 41 must fail: the fixture is composite"
    );
    let factorisation =
        BigInt::from(399_165_290_221u64) * BigInt::from(798_330_580_441u64);
    assert_eq!(
        Oracle::from_bigint(factorisation),
        oracle_n,
        "the verified factorisation must reconstruct the fixture"
    );

    check_primality(&candidate).unwrap();

    // Limitation demonstration, not a prime discovery.
    println!("CASES primality.pseudoprime_fixture = 1");
}

// ------------------------------------------------------------------- API

#[test]
fn public_accessors_are_usable_from_an_external_crate() {
    let ineligible = w(0).try_primality().unwrap();
    assert!(ineligible.is_ineligible());
    assert!(!ineligible.is_composite());
    assert_eq!(ineligible.ineligible(), Some(wide_b38::IneligibleReason::BelowTwo));
    assert!(ineligible.composite().is_none());
    assert!(ineligible.probable().is_none());
    assert!(ineligible.proven().is_none());
    assert!(ineligible.inconclusive().is_none());

    let composite = w(9).try_primality().unwrap();
    assert!(composite.is_composite());
    assert_eq!(composite.factor(), Some(3));
    assert_eq!(composite.witness(), None);
    assert_eq!(composite.rounds_attempted(), None);
    assert!(matches!(
        composite.composite(),
        Some(CompositeEvidence::SmallFactor { factor: 3 })
    ));

    let proven = w(1367).try_primality().unwrap();
    assert!(proven.is_proven_prime());
    assert!(matches!(
        proven.proven(),
        Some(PrimeEvidence::CompleteTrialDivision {
            largest_tested: Some(31)
        })
    ));

    let probable = w(318_665_857_834_031_151_167_461).try_primality().unwrap();
    assert!(probable.is_probable_prime());
    assert_eq!(probable.probable().unwrap().rounds, 12);
    assert_eq!(probable.witness(), None);

    let inconclusive = survivor(420, 76_001).try_primality().unwrap();
    assert!(inconclusive.is_inconclusive());
    assert!(inconclusive.inconclusive().is_some());

    // Clone and equality are available to external callers.
    assert_eq!(probable.clone(), probable);
    println!("CASES primality.accessors = 5");
}

#[test]
fn evidence_is_inert() {
    // A fabricated proof record is a legal value of a public type, but it does
    // not establish anything and the validator rejects it when it is false.
    let fabricated = PrimeEvidence::CompleteTrialDivision {
        largest_tested: Some(31),
    };
    assert!(support::validate_prime_evidence(&w(9), &fabricated).is_err());
    assert!(support::validate_prime_evidence(&w(1368), &fabricated).is_err());
    assert!(support::validate_prime_evidence(&w(1367), &fabricated).is_ok());

    assert!(support::validate_prime_evidence(&w(2), &PrimeEvidence::ExactSmallPrime).is_ok());
    assert!(support::validate_prime_evidence(&w(3), &PrimeEvidence::ExactSmallPrime).is_err());

    // The bound evidence validates only in its range; a genuine 1373 record
    // is accepted, but the same record is rejected at psi12 and below 1369.
    let bound = w(1373).try_primality().unwrap();
    let bound_evidence = bound.proven().unwrap();
    assert!(support::validate_prime_evidence(&w(1373), bound_evidence).is_ok());
    assert!(support::validate_prime_evidence(
        &w(318_665_857_834_031_151_167_461),
        bound_evidence
    )
    .is_err());
    assert!(support::validate_prime_evidence(&w(9), bound_evidence).is_err());

    let fabricated = CompositeEvidence::SmallFactor { factor: 5 };
    assert!(support::validate_composite_evidence(&w(7), &fabricated).is_err());
    assert!(support::validate_composite_evidence(&w(25), &fabricated).is_ok());

    let fabricated = CompositeEvidence::StrongWitness {
        base: 2,
        squarings: 0,
    };
    assert!(support::validate_composite_evidence(&w(97), &fabricated).is_err());

    println!("CASES primality.inert_evidence = 6");
}

#[test]
fn display_never_mislabels_a_probable_prime() {
    // psi12 itself is composite and passes all twelve, so it must stay probable.
    let probable = w(318_665_857_834_031_151_167_461).try_primality().unwrap();
    let text = format!("{probable}");
    assert!(text.contains("probable prime"), "got {text}");
    assert!(text.contains("not proven"), "got {text}");
    assert!(!text.starts_with("prime"), "got {text}");

    let bound = w(1373).try_primality().unwrap();
    let bound_text = format!("{bound}");
    assert!(bound_text.contains("twelve-witness bound"), "got {bound_text}");
    assert!(bound_text.contains("Sorenson-Webster 2017"), "got {bound_text}");

    let composite = w(9).try_primality().unwrap();
    assert_eq!(format!("{composite}"), "composite (small factor 3)");

    let proven = w(1367).try_primality().unwrap();
    assert!(format!("{proven}").contains("complete trial division"));

    let ineligible = w(0).try_primality().unwrap();
    assert_eq!(format!("{ineligible}"), "ineligible: below two");

    println!("CASES primality.display = 4");
}

#[test]
fn strong_witness_certificates_are_reported() {
    // 1373653 is a strong pseudoprime to bases 2 and 3 and fails at 5.
    let result = w(1_373_653).try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert!(result.factor().is_none(), "no small factor");
    assert_eq!(result.witness(), Some(5));
    assert_eq!(result.rounds_attempted(), Some(3));
    match result.composite().unwrap() {
        CompositeEvidence::StrongWitness { base, squarings } => {
            assert_eq!(*base, 5);
            let oracle_n = Oracle::from_digits(w(1_373_653).as_digits());
            let trace = Oracle::witness_trace(&oracle_n, 5).unwrap();
            assert_eq!(*squarings, trace.squarings, "squaring count must match");
        }
        other => panic!("unexpected certificate: {other:?}"),
    }
    check_primality(&w(1_373_653)).unwrap();

    // 25326001 is a strong pseudoprime to 2, 3 and 5 and fails at 7.
    let result = w(25_326_001).try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert_eq!(result.witness(), Some(7));
    check_primality(&w(25_326_001)).unwrap();

    println!("CASES primality.strong_witness = 2");
}

#[test]
fn nontrivial_square_root_branch_is_exercised() {
    // 5461 = 43 * 127. The smallest prime factor is 43, above the filter list,
    // so the candidate reaches the witness chain and fails there.
    let n = w(5_461);
    assert_eq!(n.len(), 3);
    assert!(n.cmp_signed(&w(1_369)) != std::cmp::Ordering::Less);
    for prime in SMALL_FILTER {
        assert!(
            !n.try_rem_euclidean(&w(i128::from(prime))).unwrap().is_zero(),
            "5461 must pass the filter at {prime}"
        );
    }

    let result = n.try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Composite);
    assert!(
        result.factor().is_none(),
        "the small-prime filter must not catch 5461"
    );

    match result.composite().unwrap() {
        CompositeEvidence::NontrivialSqrtOfOne { base, squarings } => {
            assert_eq!(*base, 2);
            assert_eq!(*squarings, 1);
        }
        other => panic!("unexpected certificate: {other:?}"),
    }
    assert_eq!(result.witness(), Some(2));
    assert_eq!(result.rounds_attempted(), Some(1));

    // Independent arithmetic: 128 is a nontrivial square root of one mod 5461.
    let root = w(128);
    assert_ne!(root, w(1));
    assert_ne!(root, w(5_460));
    let squared_native = root
        .try_mul(&root)
        .unwrap()
        .try_rem_euclidean(&n)
        .unwrap();
    assert_eq!(squared_native, w(1));
    let oracle_root = Oracle::from_digits(root.as_digits());
    let oracle_n = Oracle::from_digits(n.as_digits());
    assert_eq!(
        Oracle::mul_mod(&oracle_root, &oracle_root, &oracle_n).unwrap(),
        Oracle::from_digits(w(1).as_digits())
    );
    assert_eq!(
        Oracle::witness_trace(&oracle_n, 2).unwrap().kind,
        support::oracle::WitnessKind::HitOne(1),
        "the independent trace must show the root at index 1"
    );

    // The genuine evidence satisfies the validator, and the classifier agrees
    // with the independent oracle.
    validate_composite_evidence(&n, result.composite().unwrap()).unwrap();
    check_primality(&n).unwrap();

    println!("CASES primality.nontrivial_root = 1");
}

#[test]
fn nontrivial_square_root_evidence_is_validated() {
    let n = w(5_461);
    let genuine = CompositeEvidence::NontrivialSqrtOfOne {
        base: 2,
        squarings: 1,
    };
    assert!(validate_composite_evidence(&n, &genuine).is_ok());

    // Wrong squaring index for a base that really does hit 1.
    let wrong_index = CompositeEvidence::NontrivialSqrtOfOne {
        base: 2,
        squarings: 2,
    };
    assert!(validate_composite_evidence(&n, &wrong_index).is_err());

    // A base that never reaches 1 for this candidate.
    let wrong_base = CompositeEvidence::NontrivialSqrtOfOne {
        base: 3,
        squarings: 1,
    };
    assert!(validate_composite_evidence(&n, &wrong_base).is_err());

    // Genuine evidence transplanted onto a candidate where base 2 reaches n-1
    // instead of 1.
    assert!(validate_composite_evidence(&w(1_373_653), &genuine).is_err());

    // Genuine evidence transplanted onto a candidate whose chain is exhausted.
    assert!(validate_composite_evidence(&w(9), &genuine).is_err());

    println!("CASES primality.root_validator = 5");
}

#[test]
fn work_spent_is_none_before_the_meter() {
    // Ineligible input, the two proof paths, the parity rejection, and the
    // trial-division composite below 1369 are all decided before any meter.
    for n in [0i128, 1, -7, 2, 9, 1367, 1368] {
        let result = w(n).try_primality().unwrap();
        assert_eq!(result.work_spent(), None, "n = {n}");
    }
    assert!(w(2).try_primality().unwrap().is_proven_prime());
    assert_eq!(w(1367).try_primality().unwrap().proven(), Some(&PrimeEvidence::CompleteTrialDivision { largest_tested: Some(31) }));
    assert_eq!(w(1368).try_primality().unwrap().factor(), Some(2));
    assert_eq!(w(9).try_primality().unwrap().factor(), Some(3));

    println!("CASES primality.work_none = 7");
}

#[test]
fn work_spent_reports_filter_and_witness_charges() {
    // Filter composite: the atomic charge is 77 per digit, even though the
    // first division already finds the factor.
    let n = w(2_047);
    assert_eq!(n.len(), 3);
    let result = n.try_primality().unwrap();
    assert_eq!(result.factor(), Some(23));
    assert_eq!(result.work_spent(), Some(77 * 3));

    // The same at a larger width.
    let wide = multiple_of(3, 26, 72_100);
    assert_eq!(wide.len(), 26);
    let result = wide.try_primality().unwrap();
    assert_eq!(result.factor(), Some(3));
    assert_eq!(result.work_spent(), Some(77 * 26));

    // Witness composite, 1,373,653: w = 5, s = 2, D = 4.
    // prologue 77*5 + 7*5*2 = 455; three exponentiation charges of
    // (36 + 8*3) * 15 * 5^2 = 22,500; two squarings of 375.
    let result = w(1_373_653).try_primality().unwrap();
    assert_eq!(result.witness(), Some(5));
    assert_eq!(result.work_spent(), Some(68_705));

    // 25,326,001: w = 5, s = 4, D = 5.
    // prologue 77*5 + 7*5*4 = 525; four exponentiation charges of
    // (36 + 8*4) * 15 * 5^2 = 25,500; three squarings of 375.
    let result = w(25_326_001).try_primality().unwrap();
    assert_eq!(result.witness(), Some(7));
    assert_eq!(result.work_spent(), Some(103_650));

    println!("CASES primality.work_composite = 4");
}

#[test]
fn work_spent_reports_witness_outcomes_and_inconclusive() {
    // 1373: w = 3, s = 2, D = 2. The bound path keeps the meter.
    // prologue 77*3 + 7*3*2 = 273; twelve charges of (36 + 8*1)*15*9 = 5,940;
    // five squarings of 135.
    let result = w(1_373).try_primality().unwrap();
    assert_eq!(result.classification(), Classification::ProvenPrime);
    assert_eq!(result.work_spent(), Some(72_228));

    // 65,537 = 2^16 + 1: w = 4, s = 16, D = 1.
    // prologue 77*4 + 7*4*16 = 756; twelve charges of 36*15*16 = 8,640;
    // 162 squarings of 240.
    let result = w(65_537).try_primality().unwrap();
    assert_eq!(result.classification(), Classification::ProvenPrime);
    assert_eq!(result.work_spent(), Some(143_316));

    // The budget fixture reports exactly its prologue, and the accessor must
    // agree with the InconclusiveReport field.
    let candidate = survivor(420, 74_001);
    let result = candidate.try_primality().unwrap();
    assert_eq!(result.classification(), Classification::Inconclusive);
    let report = result.inconclusive().unwrap();
    assert_eq!(result.work_spent(), Some(report.work_spent));
    assert_eq!(result.work_spent(), Some(44_100));

    println!("CASES primality.work_prime = 3");
}

#[test]
fn work_spent_is_deterministic_and_clone_safe() {
    let n = w(25_326_001);
    let first = n.try_primality().unwrap();
    let second = n.try_primality().unwrap();
    assert_eq!(first, second);
    assert_eq!(first.work_spent(), second.work_spent());
    assert_eq!(first.composite(), second.composite());
    assert_eq!(first.classification(), second.classification());
    let cloned = first.clone();
    assert_eq!(cloned.work_spent(), first.work_spent());
    assert_eq!(cloned, first);

    println!("CASES primality.work_deterministic = 1");
}

#[test]
fn deterministic_twelve_witness_bound() {
    use Classification::{Composite, ProbablePrime, ProvenPrime};
    let psi12: i128 = 318_665_857_834_031_151_167_461;
    let cases: [(i128, Classification); 20] = [
        (psi12, ProbablePrime),
        (psi12 - 1, Composite),
        (psi12 - 2, Composite),
        (psi12 - 20, ProvenPrime),
        (psi12 + 2, Composite),
        (psi12 + 22, ProbablePrime),
        (3_825_123_056_546_413_051, Composite),
        (3_317_044_064_679_887_385_961_981, ProbablePrime),
        (667_636_712_015_520_329_618_581, ProbablePrime),
        (552_727_880_697_763_694_556_181, ProbablePrime),
        (399_165_290_221, ProvenPrime),
        (798_330_580_441, ProvenPrime),
        (1367, ProvenPrime),
        (1369, Composite),
        (1373, ProvenPrime),
        (65_537, ProvenPrime),
        (2_305_843_009_213_693_951, ProvenPrime),
        (9_223_372_036_854_775_783, ProvenPrime),
        (18_446_744_073_709_551_557, ProvenPrime),
        (18_446_744_073_709_551_615, Composite),
    ];
    for (n, expected) in cases {
        let result = w(n).try_primality().unwrap();
        assert_eq!(result.classification(), expected, "n = {n}");
        check_primality(&w(n)).unwrap();
    }
    println!("CASES primality.twelve_witness_bound = {}", cases.len());
}

#[test]
fn twelve_witness_evidence_is_validated() {
    let genuine = w(1373).try_primality().unwrap();
    let evidence = genuine.proven().unwrap();
    assert!(support::validate_prime_evidence(&w(1373), evidence).is_ok());

    // Wrong witness list.
    let mut wrong = FIXED_WITNESSES;
    wrong[11] = 41;
    let forged = PrimeEvidence::TwelveWitnessBound {
        witness_set: wide_b38::WitnessSetId::FixedFirstTwelvePrimes,
        witnesses: wrong,
        decomposition_s: 2,
    };
    assert!(support::validate_prime_evidence(&w(1373), &forged).is_err());

    // Wrong decomposition exponent.
    let forged = PrimeEvidence::TwelveWitnessBound {
        witness_set: wide_b38::WitnessSetId::FixedFirstTwelvePrimes,
        witnesses: FIXED_WITNESSES,
        decomposition_s: 3,
    };
    assert!(support::validate_prime_evidence(&w(1373), &forged).is_err());

    // Even candidate in range.
    assert!(support::validate_prime_evidence(&w(1370), evidence).is_err());

    // Composite below psi12: the witnesses cannot all pass.
    let forged = PrimeEvidence::TwelveWitnessBound {
        witness_set: wide_b38::WitnessSetId::FixedFirstTwelvePrimes,
        witnesses: FIXED_WITNESSES,
        decomposition_s: 1,
    };
    assert!(support::validate_prime_evidence(
        &w(318_665_857_834_031_151_167_459),
        &forged
    )
    .is_err());

    println!("CASES primality.twelve_witness_evidence = 5");
}
