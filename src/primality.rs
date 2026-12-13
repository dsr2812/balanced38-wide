//! Native Miller–Rabin primality classification.
//!
//! The classifier uses only the established native operations: subtraction,
//! Euclidean division, modular exponentiation and modular multiplication. The
//! candidate is never converted to a fixed-width integer.
//!
//! # Result semantics
//!
//! [`Primality`] reports one of five outcomes, which are not interchangeable:
//!
//! * [`Classification::Composite`] — a certificate was found: a small factor,
//!   a nontrivial square root of one, or a failing strong witness.
//! * [`Classification::ProbablePrime`] — all twelve fixed witnesses passed.
//!   This is **not** a proof of primality at arbitrary width.
//! * [`Classification::ProvenPrime`] — primality established by exhaustive
//!   trial division, by the exact case `n = 2`, or by the published
//!   twelve-witness bound below ψ₁₂ (Sorenson & Webster 2017). The bound is a
//!   published computation, not a Lean theorem and not ESTABLISHED.
//! * [`Classification::Ineligible`] — the value is not a primality candidate.
//! * [`Classification::Inconclusive`] — the deterministic work budget was
//!   exhausted before all twelve witnesses could run.
//!
//! # Evidence is inert
//!
//! Evidence values are inert records. Possessing or constructing an evidence
//! value does not create a Primality result or establish the claim it
//! describes.
//!
//! # Construction
//!
//! [`Primality`] has one private field of a private type. There is no public
//! constructor, no `Default`, no `From`/`TryFrom` and no mutable accessor, so
//! an external crate cannot build a result through the safe public API. The
//! evidence types are public and constructible on purpose: the test suite
//! fabricates them to prove that the evidence validator rejects unsound
//! claims.

use core::cmp::Ordering;
use core::fmt;

use crate::div::fallible_one;
use crate::modarith::is_one;
use crate::{ArithmeticError, WideBalanced38, MAX_OPERAND_DIGITS};

/// Deterministic work budget, in estimated **digit-by-digit multiplications**.
///
/// One unit is one multiplication of two radix-38 digit values. The unit does
/// not count comparisons, stores, divisions, remainders, allocations or loop
/// control; those are not modelled individually.
///
/// Policy, not measurement: it caps a single classification so that the
/// twelve-witness path is available to roughly 110-digit candidates and no
/// call can approach the cost of a full-width run. The ≈110-digit figure is an
/// accounting-model envelope, not a measured performance limit. Changing this
/// constant changes the envelope but not the semantics.
const MAX_WORK_DIGIT_MULTIPLIES: u64 = 2_000_000_000;

/// Digit multiplications for one modular multiplication at `width` digits.
///
/// Derived from the current implementation, not assumed: the schoolbook
/// product contributes `width²`, and the restoring reduction contributes
/// `2·width` dividend positions × 7 `mul_digit` calls × `width` digits
/// `= 14·width²`, for `15·width²` in total.
const MODMUL_DIGIT_MULTIPLIES: u64 = 15;

/// Digit multiplications inside one `mul_digit`-based division position:
/// six binary-search probes over `0..=37` plus the final quotient digit.
const MUL_DIGIT_CALLS_PER_DIVISION_DIGIT: u64 = 7;

/// Fixed witnesses, in the order used. The set is part of the result record.
const WITNESSES: [u8; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];

/// Small primes used both as the prefilter and as the trial-division list.
const SMALL_PRIMES: [u32; 11] = [3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];

/// Exclusive upper bound for complete trial division: `37² = 1369`.
///
/// Below this bound, testing every prime `p` with `p² <= n` is a complete
/// primality proof. At `n = 1369` the required set first includes 37, which
/// the small-prime filter handles instead.
const COMPLETE_TRIAL_DIVISION_BOUND: u32 = 1369;

/// The smallest strong pseudoprime to the first twelve prime bases:
/// `318,665,857,834,031,151,167,461 = 399,165,290,221 × 798,330,580,441`.
///
/// For an odd `n > 2` with `1369 <= n <` this bound, passing all twelve
/// fixed strong witnesses proves primality: there is no composite below the
/// bound that passes the first twelve prime bases. The warrant is Sorenson &
/// Webster, *Mathematics of Computation* 86 (2017) 985–1003, Theorem 1.1;
/// arXiv 2015; OEIS A014233. It is a **published computation**, not a Lean
/// theorem and not ESTABLISHED.
///
/// At `n =` this bound the strict `<` matters: the bound itself is composite
/// and passes all twelve witnesses, so it must stay `ProbablePrime`.
const DETERMINISTIC_TWELVE_BASE_BOUND: i128 = 318_665_857_834_031_151_167_461;

/// The coarse outcome of a [`Primality`] value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Classification {
    /// Not a primality candidate: negative, zero or one.
    Ineligible,
    /// Compositeness was demonstrated.
    Composite,
    /// Every fixed witness passed; primality is not established.
    ///
    /// At `n >= ψ₁₂` this is the honest label even when all twelve pass.
    ProbablePrime,
    /// Primality was proved by a complete computation: `n = 2`, complete
    /// trial division below 1369, or the published twelve-witness bound
    /// below ψ₁₂ (Sorenson & Webster 2017; not Lean, not ESTABLISHED).
    ProvenPrime,
    /// The work budget was exhausted before the test completed.
    Inconclusive,
}

/// Why a value is not a primality candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum IneligibleReason {
    /// The candidate was negative.
    Negative,
    /// The candidate was zero or one.
    BelowTwo,
}

/// Certificate of compositeness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompositeEvidence {
    /// A prime divisor no larger than 37 was found.
    SmallFactor {
        /// The divisor. Always prime; `2` or one of the small odd primes.
        factor: u8,
    },
    /// During the squaring chain a value `x` was reached with
    /// `x² ≡ 1 (mod n)` and `x ∉ {1, n-1}`, a nontrivial square root of one.
    NontrivialSqrtOfOne {
        /// Witness base, from the fixed set.
        base: u8,
        /// Squaring index at which `x` was reached.
        squarings: u32,
    },
    /// The strong-witness chain finished without reaching `n-1`.
    StrongWitness {
        /// Witness base, from the fixed set.
        base: u8,
        /// Number of squarings performed before the chain was exhausted.
        squarings: u32,
    },
}

/// Record of a probable-prime outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbableEvidence {
    /// Identifier of the fixed witness set that was used.
    pub witness_set: WitnessSetId,
    /// Witnesses in the order they were evaluated.
    pub witnesses: [u8; 12],
    /// Number of witnesses that passed. Always 12 in this outcome.
    pub rounds: u32,
    /// The `s` of `n - 1 = d · 2^s`.
    pub decomposition_s: u32,
}

/// Proof method behind a [`Classification::ProvenPrime`] outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrimeEvidence {
    /// `n = 2`, decided by the exact special case. No division was performed.
    ExactSmallPrime,
    /// `3 <= n < 1369`. Every prime `p` with `p² <= n` was tested and none
    /// divided `n`.
    CompleteTrialDivision {
        /// The largest prime `p` with `p² <= n`, or `None` when no prime was
        /// small enough (`n` in `{3, 5, 7}`).
        largest_tested: Option<u8>,
    },
    /// `1369 <= n < ψ₁₂`, all twelve fixed strong witnesses passed.
    ///
    /// ψ₁₂ = `318,665,857,834,031,151,167,461` is the smallest strong
    /// pseudoprime to the first twelve prime bases (Sorenson & Webster,
    /// *Mathematics of Computation* 86 (2017) 985–1003, Theorem 1.1;
    /// arXiv 2015; OEIS A014233). This is a **published computation**, not a
    /// Lean theorem and not ESTABLISHED. The record carries the witness set,
    /// the witness list and the decomposition `s`.
    TwelveWitnessBound {
        /// The fixed witness set that was used.
        witness_set: WitnessSetId,
        /// The twelve witnesses, in order.
        witnesses: [u8; 12],
        /// The `s` of `n - 1 = d · 2^s`.
        decomposition_s: u32,
    },
}

/// Why a classification stopped before completing the fixed witness set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InconclusiveReason {
    /// The deterministic digit-operation budget was exhausted.
    WorkBudgetExhausted,
}

/// Identifier of a witness set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WitnessSetId {
    /// `[2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37]`.
    FixedFirstTwelvePrimes,
}

/// Record of an incomplete run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InconclusiveReport {
    /// Why the run stopped.
    pub reason: InconclusiveReason,
    /// Witnesses the fixed policy asked for. Always 12.
    pub requested_rounds: u32,
    /// Witnesses that were fully evaluated and passed.
    pub completed_rounds: u32,
    /// Squarings performed inside the interrupted witness, if the run stopped
    /// mid-chain. Zero when no witness was started or the stop was between
    /// witnesses.
    pub partial_squarings: u32,
    /// The budget that was applied, in estimated digit-by-digit
    /// multiplications.
    pub work_limit: u64,
    /// Charged work before stopping, in the same unit.
    pub work_spent: u64,
    /// Identifier of the fixed witness set.
    pub witness_set: WitnessSetId,
    /// The `s` of `n - 1 = d · 2^s`.
    ///
    /// When the run stopped during decomposition, this is the number of
    /// halvings that were completed — a lower bound on the eventual `s`, not a
    /// finished decomposition.
    pub decomposition_s: u32,
}

/// Private internal representation. Never re-exported.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Verdict {
    Ineligible(IneligibleReason),
    Composite(CompositeEvidence),
    ProbablePrime(ProbableEvidence),
    ProvenPrime(PrimeEvidence),
    Inconclusive(InconclusiveReport),
}

/// The result of [`WideBalanced38::try_primality`].
///
/// The value is opaque: it can be held, cloned, compared, formatted and
/// inspected, but it cannot be constructed outside this crate. That is what
/// makes a claimed `ProvenPrime` trustworthy — the only producers are the
/// classifier and `clone`.
///
/// ```compile_fail,E0451
/// // A struct literal cannot be assembled from outside the crate.
/// let _forged = wide_b38::Primality { verdict: loop {} };
/// ```
///
/// ```compile_fail,E0603
/// // The internal verdict type is not nameable.
/// let _v: wide_b38::primality::Verdict = loop {};
/// ```
///
/// ```compile_fail,E0624
/// // There is no public constructor, not even a private one by name.
/// use wide_b38::{Primality, PrimeEvidence};
/// let _p = Primality::from_proof(PrimeEvidence::ExactSmallPrime);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Primality {
    verdict: Verdict,
    /// Metered work in digit multiplications; `None` when the result was
    /// decided before any budgeted work began.
    work: Option<u64>,
}

impl Primality {
    /// Private: the only way any `Primality` value is created initially.
    fn from_verdict(verdict: Verdict, work: Option<u64>) -> Self {
        Self { verdict, work }
    }

    /// Private: the constructor of [`Verdict::ProvenPrime`] for the work-free
    /// paths.
    ///
    /// The exact case `n = 2` and complete trial division pass through here.
    /// The twelve-witness bound path runs twelve witnesses and uses
    /// [`Self::from_proof_metered`] instead, so its work is not hidden.
    fn from_proof(evidence: PrimeEvidence) -> Self {
        Self::from_verdict(Verdict::ProvenPrime(evidence), None)
    }

    /// Private: the metered proof constructor for the twelve-witness bound.
    fn from_proof_metered(evidence: PrimeEvidence, work: u64) -> Self {
        Self::from_verdict(Verdict::ProvenPrime(evidence), Some(work))
    }

    fn from_ineligible(reason: IneligibleReason) -> Self {
        Self::from_verdict(Verdict::Ineligible(reason), None)
    }

    fn from_composite(evidence: CompositeEvidence, work: Option<u64>) -> Self {
        Self::from_verdict(Verdict::Composite(evidence), work)
    }

    fn from_probable(evidence: ProbableEvidence, work: u64) -> Self {
        Self::from_verdict(Verdict::ProbablePrime(evidence), Some(work))
    }

    fn from_inconclusive(report: InconclusiveReport) -> Self {
        let work = Some(report.work_spent);
        Self::from_verdict(Verdict::Inconclusive(report), work)
    }

    /// The coarse outcome.
    #[must_use]
    pub fn classification(&self) -> Classification {
        match &self.verdict {
            Verdict::Ineligible(_) => Classification::Ineligible,
            Verdict::Composite(_) => Classification::Composite,
            Verdict::ProbablePrime(_) => Classification::ProbablePrime,
            Verdict::ProvenPrime(_) => Classification::ProvenPrime,
            Verdict::Inconclusive(_) => Classification::Inconclusive,
        }
    }

    /// `true` when the value is not a primality candidate.
    #[must_use]
    pub fn is_ineligible(&self) -> bool {
        matches!(&self.verdict, Verdict::Ineligible(_))
    }

    /// `true` when compositeness was demonstrated.
    #[must_use]
    pub fn is_composite(&self) -> bool {
        matches!(&self.verdict, Verdict::Composite(_))
    }

    /// `true` when every fixed witness passed. Not a proof of primality.
    #[must_use]
    pub fn is_probable_prime(&self) -> bool {
        matches!(&self.verdict, Verdict::ProbablePrime(_))
    }

    /// `true` when primality was proved by a complete computation.
    #[must_use]
    pub fn is_proven_prime(&self) -> bool {
        matches!(&self.verdict, Verdict::ProvenPrime(_))
    }

    /// `true` when the work budget stopped the run.
    #[must_use]
    pub fn is_inconclusive(&self) -> bool {
        matches!(&self.verdict, Verdict::Inconclusive(_))
    }

    /// The ineligibility reason, if any.
    #[must_use]
    pub fn ineligible(&self) -> Option<IneligibleReason> {
        match &self.verdict {
            Verdict::Ineligible(reason) => Some(*reason),
            _ => None,
        }
    }

    /// The compositeness certificate, if any.
    #[must_use]
    pub fn composite(&self) -> Option<&CompositeEvidence> {
        match &self.verdict {
            Verdict::Composite(evidence) => Some(evidence),
            _ => None,
        }
    }

    /// The probable-prime record, if any.
    #[must_use]
    pub fn probable(&self) -> Option<&ProbableEvidence> {
        match &self.verdict {
            Verdict::ProbablePrime(evidence) => Some(evidence),
            _ => None,
        }
    }

    /// The primality proof record, if any.
    #[must_use]
    pub fn proven(&self) -> Option<&PrimeEvidence> {
        match &self.verdict {
            Verdict::ProvenPrime(evidence) => Some(evidence),
            _ => None,
        }
    }

    /// The incomplete-run record, if any.
    #[must_use]
    pub fn inconclusive(&self) -> Option<&InconclusiveReport> {
        match &self.verdict {
            Verdict::Inconclusive(report) => Some(report),
            _ => None,
        }
    }

    /// The small factor, when the certificate is a small factor.
    #[must_use]
    pub fn factor(&self) -> Option<u8> {
        match self.composite() {
            Some(CompositeEvidence::SmallFactor { factor }) => Some(*factor),
            _ => None,
        }
    }

    /// The witness base, when the certificate came from the witness chain.
    #[must_use]
    pub fn witness(&self) -> Option<u8> {
        match self.composite() {
            Some(CompositeEvidence::StrongWitness { base, .. })
            | Some(CompositeEvidence::NontrivialSqrtOfOne { base, .. }) => Some(*base),
            _ => None,
        }
    }

    /// Returns the digit multiplications charged by the work meter for this
    /// classification.
    ///
    /// One unit is one multiplication of two radix-38 digits. The value is the
    /// classifier's accounting meter, not elapsed CPU time and not an
    /// estimated execution cost.
    ///
    /// `None` means the result was decided before any budgeted work began:
    /// ineligible input, the exact `n = 2` case, complete trial division, or
    /// an even candidate rejected by the parity check. A composite found by
    /// the small-prime filter reports the atomic filter charge `77 × width`;
    /// a witness-based composite, a probable prime and the twelve-witness
    /// bound proof report the meter's charge; an `Inconclusive` result reports
    /// exactly its [`InconclusiveReport::work_spent`].
    #[must_use]
    pub fn work_spent(&self) -> Option<u64> {
        self.work
    }

    /// Which witness produced the certificate, as a 1-based round number.
    ///
    /// `None` for every outcome that is not a witness-based composite.
    #[must_use]
    pub fn rounds_attempted(&self) -> Option<u32> {
        self.witness().and_then(|base| {
            WITNESSES
                .iter()
                .position(|&candidate| candidate == base)
                .map(|index| index as u32 + 1)
        })
    }
}

impl fmt::Display for Primality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.verdict {
            Verdict::Ineligible(IneligibleReason::Negative) => {
                f.write_str("ineligible: negative candidate")
            }
            Verdict::Ineligible(IneligibleReason::BelowTwo) => {
                f.write_str("ineligible: below two")
            }
            Verdict::Composite(CompositeEvidence::SmallFactor { factor }) => {
                write!(f, "composite (small factor {factor})")
            }
            Verdict::Composite(CompositeEvidence::NontrivialSqrtOfOne {
                base,
                squarings,
            }) => write!(
                f,
                "composite (nontrivial square root of one from base {base} after {squarings} squarings)"
            ),
            Verdict::Composite(CompositeEvidence::StrongWitness { base, squarings }) => {
                write!(f, "composite (strong witness {base} after {squarings} squarings)")
            }
            Verdict::ProbablePrime(evidence) => write!(
                f,
                "probable prime ({} of 12 fixed witnesses passed; not proven)",
                evidence.rounds
            ),
            Verdict::ProvenPrime(PrimeEvidence::ExactSmallPrime) => {
                f.write_str("prime by the exact small-prime case (2)")
            }
            Verdict::ProvenPrime(PrimeEvidence::CompleteTrialDivision {
                largest_tested: Some(p),
            }) => write!(f, "prime by complete trial division (largest prime tested {p})"),
            Verdict::ProvenPrime(PrimeEvidence::CompleteTrialDivision {
                largest_tested: None,
            }) => f.write_str("prime by complete trial division (no prime below the root)"),
            Verdict::ProvenPrime(PrimeEvidence::TwelveWitnessBound {
                witness_set,
                witnesses,
                decomposition_s,
            }) => write!(
                f,
                "prime by the deterministic twelve-witness bound psi12 \
                 (Sorenson-Webster 2017, Theorem 1.1; {witness_set:?}; \
                 s={decomposition_s}; {} witnesses)",
                witnesses.len()
            ),
            Verdict::Inconclusive(report) => write!(
                f,
                "inconclusive: work budget exhausted after {} of {} rounds",
                report.completed_rounds, report.requested_rounds
            ),
        }
    }
}

/// Deterministic digit-multiplication meter.
struct Meter {
    limit: u64,
    spent: u64,
}

impl Meter {
    fn new(limit: u64) -> Self {
        Self { limit, spent: 0 }
    }

    /// Charge `cost` if it fits; otherwise leave the meter unchanged.
    fn try_charge(&mut self, cost: u64) -> bool {
        match self.spent.checked_add(cost) {
            Some(total) if total <= self.limit => {
                self.spent = total;
                true
            }
            _ => false,
        }
    }

    fn spent(&self) -> u64 {
        self.spent
    }

    fn limit(&self) -> u64 {
        self.limit
    }
}

/// Cost of one modular multiplication at `width` digits.
///
/// Returns `None` on overflow. Widths are bounded by [`MAX_OPERAND_DIGITS`],
/// so this is unreachable in production; the `Option` keeps the arithmetic
/// checked instead of silently saturating.
fn cost_modmul(width: usize) -> Option<u64> {
    let w = u64::try_from(width).ok()?;
    MODMUL_DIGIT_MULTIPLIES
        .checked_mul(w)?
        .checked_mul(w)
}

/// Cost of one modular exponentiation: the table of at most 36 entries plus
/// eight modular multiplications per exponent digit after the first.
fn cost_pow(width: usize, exponent_digits: usize) -> Option<u64> {
    let digits = u64::try_from(exponent_digits).ok()?;
    let chain = digits
        .checked_sub(1)?
        .checked_mul(8)?
        .checked_add(36)?;
    chain.checked_mul(cost_modmul(width)?)
}

/// Cost of the complete small-prime filter at `width` digits.
///
/// Every one-digit-divisor reduction performs
/// [`MUL_DIGIT_CALLS_PER_DIVISION_DIGIT`] digit multiplications per dividend
/// digit, for every prime in the list.
fn cost_filter(width: usize) -> Option<u64> {
    let w = u64::try_from(width).ok()?;
    let primes = u64::try_from(SMALL_PRIMES.len()).ok()?;
    primes
        .checked_mul(MUL_DIGIT_CALLS_PER_DIVISION_DIGIT)?
        .checked_mul(w)
}

/// Cost of one halving (`dividing by two`) at `width` digits.
fn cost_halving(width: usize) -> Option<u64> {
    u64::try_from(width)
        .ok()?
        .checked_mul(MUL_DIGIT_CALLS_PER_DIVISION_DIGIT)
}

/// Parity without conversion: radix 38 is even, so the least significant
/// digit decides. `& 1` on `i8` is two's complement, which equals the digit's
/// residue mod 2 for negative digits too.
fn is_odd(value: &WideBalanced38) -> bool {
    !value.is_zero() && (value.as_digits()[0] & 1) != 0
}

/// Complete trial division for `3 <= n < 1369`.
fn complete_trial_division(n: &WideBalanced38) -> Result<Primality, ArithmeticError> {
    let mut largest: Option<u8> = None;
    for prime in SMALL_PRIMES {
        let square = WideBalanced38::try_small(prime * prime)?;
        if n.cmp_signed(&square) == Ordering::Less {
            break;
        }
        let value = WideBalanced38::try_small(prime)?;
        if n.try_rem_euclidean(&value)?.is_zero() {
            return Ok(Primality::from_composite(
                CompositeEvidence::SmallFactor {
                    factor: prime as u8,
                },
                None,
            ));
        }
        largest = Some(prime as u8);
    }
    Ok(Primality::from_proof(PrimeEvidence::CompleteTrialDivision {
        largest_tested: largest,
    }))
}

/// Outcome of the small-prime filter.
enum FilterOutcome {
    /// A listed prime divides the candidate.
    SmallFactor(u8),
    /// No listed prime divides it.
    Clean,
    /// The filter could not be afforded; it was not executed.
    BudgetExhausted,
}

/// Charge the complete filter cost, then run it.
///
/// The whole cost is charged atomically *before* the first division: either
/// the filter runs in full (stopping early only when a factor is found) or it
/// does not run at all. A refused charge leaves the meter untouched.
fn small_prime_filter(
    n: &WideBalanced38,
    meter: &mut Meter,
) -> Result<FilterOutcome, ArithmeticError> {
    let Some(cost) = cost_filter(n.len()) else {
        return Ok(FilterOutcome::BudgetExhausted);
    };
    if !meter.try_charge(cost) {
        return Ok(FilterOutcome::BudgetExhausted);
    }
    for prime in SMALL_PRIMES {
        let divisor = WideBalanced38::try_small(prime)?;
        if n.try_rem_euclidean(&divisor)?.is_zero() {
            return Ok(FilterOutcome::SmallFactor(prime as u8));
        }
    }
    Ok(FilterOutcome::Clean)
}

/// Outcome of the native `n - 1 = d · 2^s` decomposition.
enum Decomposition {
    /// The decomposition finished: `d` is odd and `n - 1 = d · 2^s`.
    Complete {
        n_minus_one: WideBalanced38,
        d: WideBalanced38,
        s: u32,
    },
    /// The budget ran out; `completed_halvings` divisions were executed.
    Exhausted {
        completed_halvings: u32,
    },
}

/// Native decomposition `n - 1 = d · 2^s`.
///
/// Preconditions: `n` is odd and greater than three. Every halving is charged
/// before its division starts, so no division is ever performed that the
/// meter has not paid for. A stop leaves `d` partially reduced and reports how
/// many halvings were completed; the caller must not use a partial result.
fn try_decompose(
    n: &WideBalanced38,
    meter: &mut Meter,
) -> Result<Decomposition, ArithmeticError> {
    let one = fallible_one()?;
    let two = WideBalanced38::try_small(2)?;
    let Some(halving_cost) = cost_halving(n.len()) else {
        return Ok(Decomposition::Exhausted {
            completed_halvings: 0,
        });
    };
    let n_minus_one = n.try_sub(&one)?;
    let mut d = n_minus_one.clone();
    let mut s = 0u32;
    while !is_odd(&d) {
        if !meter.try_charge(halving_cost) {
            return Ok(Decomposition::Exhausted {
                completed_halvings: s,
            });
        }
        let (quotient, remainder) = d.try_div_rem_euclidean(&two)?;
        debug_assert!(remainder.is_zero(), "halving a non-even value");
        d = quotient;
        s += 1;
        debug_assert!(s <= 21_495, "two-adic exponent exceeded its bound");
    }
    debug_assert!(s >= 1, "n - 1 must be even for odd n");
    Ok(Decomposition::Complete { n_minus_one, d, s })
}

/// Outcome of one strong-witness evaluation.
enum WitnessOutcome {
    /// The witness passed.
    Pass,
    /// The chain was exhausted without reaching `n-1`.
    Strong { squarings: u32 },
    /// A nontrivial square root of one was found.
    Root { squarings: u32 },
    /// The budget ran out inside the squaring chain.
    Budget { squarings: u32 },
}

/// Strong probable-prime test for one base.
fn strong_witness(
    n: &WideBalanced38,
    n_minus_one: &WideBalanced38,
    d: &WideBalanced38,
    s: u32,
    base: u32,
    squaring_cost: u64,
    meter: &mut Meter,
) -> Result<WitnessOutcome, ArithmeticError> {
    let witness = WideBalanced38::try_small(base)?;
    let mut x = witness.try_pow_mod(d, n)?;
    if is_one(&x) || x == *n_minus_one {
        return Ok(WitnessOutcome::Pass);
    }
    let mut squarings = 0u32;
    for _ in 1..s {
        if !meter.try_charge(squaring_cost) {
            return Ok(WitnessOutcome::Budget { squarings });
        }
        x = x.try_mul_mod(&x, n)?;
        squarings += 1;
        if x == *n_minus_one {
            return Ok(WitnessOutcome::Pass);
        }
        if is_one(&x) {
            return Ok(WitnessOutcome::Root { squarings });
        }
    }
    Ok(WitnessOutcome::Strong { squarings })
}

impl WideBalanced38 {
    /// Classify this value: composite, probable prime, proven prime,
    /// ineligible, or inconclusive.
    ///
    /// # Contract
    ///
    /// The validation order is fixed:
    ///
    /// 1. narrower than or equal to 4096 digits, otherwise
    ///    [`ArithmeticError::OperandTooLong`];
    /// 2. negative → `Ineligible(Negative)`;
    /// 3. zero or one → `Ineligible(BelowTwo)`;
    /// 4. two → `ProvenPrime(ExactSmallPrime)`;
    /// 5. even and greater than two → `Composite(SmallFactor { factor: 2 })`;
    /// 6. odd and below 1369 → complete trial division;
    /// 7. surviving 1369 → small-prime filter over `3..=37`;
    /// 8. survivors → native decomposition and the budgeted twelve-witness
    ///    Miller–Rabin test; below ψ₁₂ a full pass is a published-bound
    ///    proof, at or above it the result stays probable.
    ///
    /// # Algorithm
    ///
    /// For odd `n > 3`, write `n - 1 = d · 2^s` with `d` odd. For each witness
    /// `a`, compute `x = a^d mod n`. The witness passes when `x` is `1` or
    /// `n-1`, or when some `x^(2^j)` reaches `n-1` for `1 <= j < s`. Reaching
    /// `1` earlier is a nontrivial square root of one and proves compositeness
    /// directly. Exhausting the chain without reaching `n-1` is a strong
    /// witness and proves compositeness by Fermat's theorem.
    ///
    /// # What a pass means
    ///
    /// The witness set is fixed and public, so the usual random-witness error
    /// bound does **not** apply. Passing all twelve below ψ₁₂ is a proof via
    /// the published Sorenson–Webster bound; at or above ψ₁₂ it means only
    /// that no compositeness was demonstrated. A pass there is not a proof of
    /// primality, and known composites pass the first twelve prime bases.
    ///
    /// # Resource policy
    ///
    /// The run is charged against a fixed, deterministic budget counted in
    /// **estimated digit-by-digit multiplications** — one unit is one
    /// multiplication of two radix-38 digits. Comparisons, stores, divisions,
    /// remainders, allocations and loop control are not counted as separate
    /// units. The charge model is implementation-dependent:
    ///
    /// * modular multiplication — `15 × width²`, derived from the schoolbook
    ///   product plus the restoring reduction;
    /// * modular exponentiation — `(36 + 8·(D−1))` modular multiplications,
    ///   an upper bound for the radix-38 algorithm;
    /// * small-prime filter — `11 × 7 × width`, charged atomically before the
    ///   filter runs;
    /// * decomposition — `7 × width` per halving, charged before that
    ///   division.
    ///
    /// Every charge is attempted before the work it pays for. When a charge
    /// does not fit, the work does not start and the outcome is `Inconclusive`,
    /// never `ProbablePrime` and never `Composite`. The two-billion limit is
    /// **not** two billion general-purpose CPU operations, and the
    /// ≈110-digit envelope it implies is an accounting-model estimate, not a
    /// measured performance limit; wall-clock calibration is deferred to
    /// A9.4. A candidate that is proven composite returns before the budget
    /// matters.
    ///
    /// # Errors
    ///
    /// [`ArithmeticError::OperandTooLong`] beyond the public 4096-digit
    /// policy, or [`ArithmeticError::AllocationFailed`]. No other error can
    /// arise: the divisors are constants and the exponent is positive.
    pub fn try_primality(&self) -> Result<Primality, ArithmeticError> {
        if self.len() > MAX_OPERAND_DIGITS {
            return Err(ArithmeticError::OperandTooLong {
                digits: self.len(),
                limit: MAX_OPERAND_DIGITS,
            });
        }
        if self.is_negative() {
            return Ok(Primality::from_ineligible(IneligibleReason::Negative));
        }
        if self.is_zero() || is_one(self) {
            return Ok(Primality::from_ineligible(IneligibleReason::BelowTwo));
        }

        let two = WideBalanced38::try_small(2)?;
        if self.cmp_signed(&two) == Ordering::Equal {
            return Ok(Primality::from_proof(PrimeEvidence::ExactSmallPrime));
        }
        if !is_odd(self) {
            return Ok(Primality::from_composite(
                CompositeEvidence::SmallFactor { factor: 2 },
                None,
            ));
        }

        let bound = WideBalanced38::try_small(COMPLETE_TRIAL_DIVISION_BOUND)?;
        if self.cmp_signed(&bound) == Ordering::Less {
            return complete_trial_division(self);
        }

        let mut meter = Meter::new(MAX_WORK_DIGIT_MULTIPLIES);

        match small_prime_filter(self, &mut meter)? {
            FilterOutcome::SmallFactor(prime) => {
                return Ok(Primality::from_composite(
                    CompositeEvidence::SmallFactor { factor: prime },
                    Some(meter.spent()),
                ));
            }
            FilterOutcome::Clean => {}
            FilterOutcome::BudgetExhausted => {
                return Ok(Primality::from_inconclusive(inconclusive_report(
                    0, 0, &meter, 0,
                )));
            }
        }

        let (n_minus_one, d, s) = match try_decompose(self, &mut meter)? {
            Decomposition::Complete { n_minus_one, d, s } => (n_minus_one, d, s),
            Decomposition::Exhausted { completed_halvings } => {
                return Ok(Primality::from_inconclusive(inconclusive_report(
                    0,
                    0,
                    &meter,
                    completed_halvings,
                )));
            }
        };

        run_witnesses(self, &n_minus_one, &d, s, &mut meter)
    }
}

/// Report builder for every budget stop.
fn inconclusive_report(
    completed_rounds: u32,
    partial_squarings: u32,
    meter: &Meter,
    decomposition_s: u32,
) -> InconclusiveReport {
    InconclusiveReport {
        reason: InconclusiveReason::WorkBudgetExhausted,
        requested_rounds: WITNESSES.len() as u32,
        completed_rounds,
        partial_squarings,
        work_limit: meter.limit(),
        work_spent: meter.spent(),
        witness_set: WitnessSetId::FixedFirstTwelvePrimes,
        decomposition_s,
    }
}

/// The twelve-witness loop, charged against `meter`.
///
/// The meter is a parameter so the budget arithmetic can be exercised with a
/// small limit in unit tests. Production always passes a meter bounded by
/// [`MAX_WORK_DIGIT_MULTIPLIES`].
fn run_witnesses(
    n: &WideBalanced38,
    n_minus_one: &WideBalanced38,
    d: &WideBalanced38,
    s: u32,
    meter: &mut Meter,
) -> Result<Primality, ArithmeticError> {
    let width = n.len();
    let Some(pow_cost) = cost_pow(width, d.len()) else {
        return Ok(Primality::from_inconclusive(inconclusive_report(
            0, 0, meter, s,
        )));
    };
    let Some(squaring_cost) = cost_modmul(width) else {
        return Ok(Primality::from_inconclusive(inconclusive_report(
            0, 0, meter, s,
        )));
    };
    for (index, &base) in WITNESSES.iter().enumerate() {
        if !meter.try_charge(pow_cost) {
            return Ok(Primality::from_inconclusive(inconclusive_report(
                index as u32,
                0,
                meter,
                s,
            )));
        }
        match strong_witness(
            n,
            n_minus_one,
            d,
            s,
            u32::from(base),
            squaring_cost,
            meter,
        )? {
            WitnessOutcome::Pass => {}
            WitnessOutcome::Strong { squarings } => {
                return Ok(Primality::from_composite(
                    CompositeEvidence::StrongWitness { base, squarings },
                    Some(meter.spent()),
                ));
            }
            WitnessOutcome::Root { squarings } => {
                return Ok(Primality::from_composite(
                    CompositeEvidence::NontrivialSqrtOfOne { base, squarings },
                    Some(meter.spent()),
                ));
            }
            WitnessOutcome::Budget { squarings } => {
                return Ok(Primality::from_inconclusive(inconclusive_report(
                    index as u32,
                    squarings,
                    meter,
                    s,
                )));
            }
        }
    }
    // Sorenson–Webster 2017, Theorem 1.1: below psi12, a composite cannot
    // pass all twelve fixed strong witnesses. The strict `<` is essential;
    // psi12 itself passes all twelve and must stay probable.
    let bound = WideBalanced38::from_i128(DETERMINISTIC_TWELVE_BASE_BOUND);
    if n.cmp_signed(&bound) == Ordering::Less {
        return Ok(Primality::from_proof_metered(
            PrimeEvidence::TwelveWitnessBound {
                witness_set: WitnessSetId::FixedFirstTwelvePrimes,
                witnesses: WITNESSES,
                decomposition_s: s,
            },
            meter.spent(),
        ));
    }
    Ok(Primality::from_probable(
        ProbableEvidence {
            witness_set: WitnessSetId::FixedFirstTwelvePrimes,
            witnesses: WITNESSES,
            rounds: WITNESSES.len() as u32,
            decomposition_s: s,
        },
        meter.spent(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_never_exceeds_its_limit() {
        let mut meter = Meter::new(100);
        assert!(meter.try_charge(60));
        assert!(!meter.try_charge(50));
        assert_eq!(meter.spent(), 60);
        assert!(meter.try_charge(40));
        assert_eq!(meter.spent(), 100);
        assert!(!meter.try_charge(1));
    }

    #[test]
    fn meter_rejects_overflowing_charges() {
        let mut meter = Meter::new(u64::MAX);
        assert!(meter.try_charge(u64::MAX));
        assert!(!meter.try_charge(1));
    }

    #[test]
    fn costs_are_monotone_in_width() {
        assert!(cost_modmul(1).unwrap() < cost_modmul(2).unwrap());
        assert!(cost_modmul(4096).unwrap() <= 15u64 * 4096 * 4096);
        assert!(cost_pow(100, 99).unwrap() > cost_pow(100, 1).unwrap());
        assert!(cost_pow(1, 1).unwrap() > 0);
    }

    #[test]
    fn cost_calculations_are_checked_not_saturated() {
        // A width that cannot be represented or whose square overflows must
        // produce a refusal, never a wrapped or saturated small cost.
        assert_eq!(cost_modmul(usize::MAX), None);
        assert_eq!(cost_pow(usize::MAX, 1), None);
        assert_eq!(cost_filter(usize::MAX), None);
        assert_eq!(cost_halving(usize::MAX), None);
        assert_eq!(cost_pow(1, 0), None, "an empty exponent is refused");
        assert!(cost_modmul(0).is_some());
        assert_eq!(cost_modmul(0), Some(0));
    }

    #[test]
    fn filter_cost_is_seventy_seven_per_digit() {
        for width in [1usize, 2, 26, 420, 4096] {
            assert_eq!(cost_filter(width), Some(77 * width as u64), "{width}");
        }
    }

    #[test]
    fn halving_cost_is_seven_per_digit() {
        for width in [1usize, 2, 26, 420, 4096] {
            assert_eq!(cost_halving(width), Some(7 * width as u64), "{width}");
        }
    }

    #[test]
    fn decomposition_of_small_odds() {
        let check = |n: i128, expected_s: u32, expected_d: i128| {
            let value = WideBalanced38::from_i128(n);
            let mut meter = Meter::new(u64::MAX);
            let decomposition = try_decompose(&value, &mut meter).expect("decomposition");
            let (d, s) = match decomposition {
                Decomposition::Complete { d, s, .. } => (d, s),
                Decomposition::Exhausted { .. } => panic!("unexpected exhaustion for {n}"),
            };
            assert_eq!(s, expected_s, "s for {n}");
            assert_eq!(d, WideBalanced38::from_i128(expected_d), "d for {n}");
            assert_eq!(
                meter.spent(),
                cost_halving(value.len()).unwrap() * u64::from(s),
                "each halving is charged exactly once for {n}"
            );
        };
        check(5, 2, 1); // 4 = 1 * 2^2
        check(7, 1, 3); // 6 = 3 * 2^1
        check(9, 3, 1); // 8 = 1 * 2^3
        check(1367, 1, 683);
        check(1369, 3, 171);
    }

    #[test]
    fn decomposition_charges_before_each_halving() {
        // 65537 = 2^16 + 1: sixteen halvings are needed.
        let n = WideBalanced38::from_i128(65_537);
        let cost = cost_halving(n.len()).unwrap();
        assert_eq!(cost, 7 * n.len() as u64);

        // Budget for fifteen halvings: the sixteenth is never started.
        let mut meter = Meter::new(15 * cost);
        match try_decompose(&n, &mut meter).expect("decomposition") {
            Decomposition::Exhausted { completed_halvings } => {
                assert_eq!(completed_halvings, 15);
            }
            Decomposition::Complete { .. } => panic!("must not complete"),
        }
        assert_eq!(meter.spent(), 15 * cost, "exactly fifteen halvings charged");

        // Budget for sixteen: the decomposition completes and charges all of
        // them, no more.
        let mut meter = Meter::new(16 * cost);
        match try_decompose(&n, &mut meter).expect("decomposition") {
            Decomposition::Complete { s, .. } => assert_eq!(s, 16),
            Decomposition::Exhausted { .. } => panic!("must complete"),
        }
        assert_eq!(meter.spent(), 16 * cost);

        // A zero budget stops before the first division and reports zero
        // completed halvings with nothing spent.
        let mut meter = Meter::new(0);
        match try_decompose(&n, &mut meter).expect("decomposition") {
            Decomposition::Exhausted { completed_halvings } => {
                assert_eq!(completed_halvings, 0);
            }
            Decomposition::Complete { .. } => panic!("must not complete"),
        }
        assert_eq!(meter.spent(), 0);
    }

    #[test]
    fn filter_charge_gates_execution() {
        // 2047 = 23 * 89 is caught by the filter at 23.
        let n = WideBalanced38::from_i128(2_047);
        let cost = cost_filter(n.len()).unwrap();
        assert_eq!(cost, 77 * n.len() as u64);

        // Enough budget: the factor is found and the full filter is charged.
        let mut meter = Meter::new(cost);
        match small_prime_filter(&n, &mut meter).expect("filter") {
            FilterOutcome::SmallFactor(prime) => assert_eq!(prime, 23),
            _ => panic!("2047 must be caught at 23"),
        }
        assert_eq!(meter.spent(), cost);

        // One unit short: nothing runs, nothing is spent, and the factor is
        // not reported.
        let mut meter = Meter::new(cost - 1);
        match small_prime_filter(&n, &mut meter).expect("filter") {
            FilterOutcome::BudgetExhausted => {}
            _ => panic!("the filter must be refused"),
        }
        assert_eq!(meter.spent(), 0);

        // A clean candidate passes the same charge.
        let mut meter = Meter::new(cost);
        match small_prime_filter(&WideBalanced38::from_i128(2_027), &mut meter).expect("filter") {
            FilterOutcome::Clean => {}
            _ => panic!("2027 has no factor in the list"),
        }
        assert_eq!(meter.spent(), cost);
    }

    #[test]
    fn overflow_refuses_without_mutating_the_meter() {
        let mut meter = Meter::new(u64::MAX - 1);
        assert!(meter.try_charge(10));
        assert_eq!(meter.spent(), 10);
        assert!(!meter.try_charge(u64::MAX), "addition overflow must refuse");
        assert_eq!(meter.spent(), 10, "a refused charge changes nothing");
        assert!(!meter.try_charge(u64::MAX - 10), "the limit still binds");
        assert_eq!(meter.spent(), 10);
    }

    #[test]
    fn budget_stops_between_witnesses() {
        // 10007 is prime; at three digits each witness costs
        // (8*2 + 36) * 15 * 9 = 7020, so two fit in 15_000 and three do not.
        let n = WideBalanced38::from_i128(10_007);
        let mut prologue = Meter::new(u64::MAX);
        let (n_minus_one, d, s) = match try_decompose(&n, &mut prologue).expect("decomposition") {
            Decomposition::Complete { n_minus_one, d, s } => (n_minus_one, d, s),
            Decomposition::Exhausted { .. } => panic!("must complete"),
        };
        let mut meter = Meter::new(15_000);
        let result = run_witnesses(&n, &n_minus_one, &d, s, &mut meter).expect("witnesses");
        let report = result.inconclusive().expect("inconclusive");
        assert_eq!(report.completed_rounds, 2);
        assert_eq!(report.partial_squarings, 0);
        assert_eq!(report.work_spent, 14_040);
        assert_eq!(report.work_limit, 15_000, "the record carries the meter's limit");
        assert!(!result.is_probable_prime());
    }

    #[test]
    fn budget_can_stop_inside_the_squaring_chain() {
        // 65537 is the Fermat prime 2^16 + 1: s = 16 and d = 1.
        let n = WideBalanced38::from_i128(65_537);
        let mut prologue = Meter::new(u64::MAX);
        let (n_minus_one, d, s) = match try_decompose(&n, &mut prologue).expect("decomposition") {
            Decomposition::Complete { n_minus_one, d, s } => (n_minus_one, d, s),
            Decomposition::Exhausted { .. } => panic!("must complete"),
        };
        assert_eq!(s, 16);
        let width = n.len();
        let pow_cost = cost_pow(width, d.len()).unwrap();
        let squaring = cost_modmul(width).unwrap();
        let mut meter = Meter::new(pow_cost + 3 * squaring);
        let result = run_witnesses(&n, &n_minus_one, &d, s, &mut meter).expect("witnesses");
        let report = result.inconclusive().expect("inconclusive");
        assert_eq!(report.completed_rounds, 0);
        assert_eq!(report.partial_squarings, 3);
    }

    #[test]
    fn parity_matches_the_least_significant_digit() {
        for v in -40i128..=40 {
            let value = WideBalanced38::from_i128(v);
            assert_eq!(is_odd(&value), v.rem_euclid(2) == 1, "parity of {v}");
        }
    }
}
