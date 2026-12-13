## 0.2.0 — 13 December 2026

- **Breaking:** `PrimeEvidence` gains `TwelveWitnessBound { witness_set,
  witnesses, decomposition_s }`; exhaustive matches must add the arm.
- `ProvenPrime` for odd `1369 <= n < ψ₁₂` when all twelve fixed strong
  witnesses pass (Sorenson & Webster, *Math. Comp.* 86 (2017), Theorem 1.1;
  OEIS A014233). **PROVED (paper + code)**, not Lean, not ESTABLISHED.
- `ψ₁₂` itself and everything above stays `ProbablePrime` / `Inconclusive`.
- The bound path reports the work meter (`Some(meter.spent())`).

# Changelog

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
