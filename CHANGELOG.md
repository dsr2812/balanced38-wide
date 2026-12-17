# Changelog

## 0.3.1 — 17 December 2026

- Packaging and test fix only: packaged-crate tests no longer depend on the
  unpublished path dev-dependency `b38_oracle`. The independent BigUint test
  oracle is embedded at `tests/support/oracle.rs`; dev-dependencies are
  registry crates `balanced38 = "1.2.2"`, `num-bigint = "0.4.8"` and
  `num-traits = "0.2.19"`. No public API, algorithm or arithmetic behaviour
  change; `[dependencies]` remains empty.

## 0.3.0 — 15 December 2026

- New public `WideBalanced38::try_gcd`: greatest common divisor as a canonical
  nonnegative value, computed with a dense base-38 binary gcd
  (`gcd(0, 0) = 0`, `gcd(a, 0) = |a|`; operand signs are ignored;
  `OperandTooLong` / `AllocationFailed` errors are documented).
- Exactness-preserving fast paths: Euclidean division skips leading zero
  quotient steps, uses a top-digit quotient estimate with exact correction,
  and has a one-pass dense scalar branch for divisors of at most three
  balanced digits (including ±1); multiplication has fast paths for ±1 and
  one-digit operands. Division and multiplication results are unchanged.
- Test-only dev-dependency `balanced38` bumped to 1.2.2 (the previous 1.2.1
  was yanked); the native arithmetic path does not link it.

## 0.2.0 — 13 December 2026

- **Breaking:** `PrimeEvidence` gains `TwelveWitnessBound { witness_set,
  witnesses, decomposition_s }`; exhaustive matches must add the arm.
- `ProvenPrime` for odd `1369 <= n < ψ₁₂` when all twelve fixed strong
  witnesses pass (Sorenson & Webster, *Math. Comp.* 86 (2017), Theorem 1.1;
  OEIS A014233). **PROVED (paper + code)**, not Lean, not ESTABLISHED.
- `ψ₁₂` itself and everything above stays `ProbablePrime` / `Inconclusive`.
- The bound path reports the work meter (`Some(meter.spent())`).

## 0.1.1 — 10 December 2026

- Metadata patch: README badges (CI, crates.io, docs.rs, MIT) and the
  `documentation` link to docs.rs. No code changes.

## 0.1.0 — 10 December 2026

- Native arbitrary-width balanced base-38 integers, digits `[-18, +19]`,
  little-endian; zero is the empty digit vector.
- Add, subtract, multiply, Euclidean divide/remainder, modular add/sub/mul,
  modular exponentiation, and the twelve-witness probable-prime classifier.
- Text forms: the digit-vector `Display`/`FromStr` and the compact
  `to_base38_string` / `try_from_base38_str` spelling.
- No normal dependencies; the BigUint oracle is test-only.
- `#![forbid(unsafe_code)]`; `#![deny(missing_docs)]`.
- Limits: the derived i64 column guard and the practical 4096-digit
  multiplicand policy.
- Initial release; 0.x research preview, API may change. MIT.
