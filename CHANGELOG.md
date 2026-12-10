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
