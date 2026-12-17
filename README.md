# `wide_b38`

[![CI](https://github.com/dsr2812/balanced38-wide/actions/workflows/ci.yml/badge.svg)](https://github.com/dsr2812/balanced38-wide/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/wide_b38.svg)](https://crates.io/crates/wide_b38)
[![docs.rs](https://docs.rs/wide_b38/badge.svg)](https://docs.rs/wide_b38)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

Native arbitrary-width **balanced base-38** integers.

Radix 38, digits `[-18, +19]`, little-endian. Zero is the empty digit vector;
interior zero digits are legal; a trailing zero digit is not. The asymmetric
digit set is load-bearing and must not be “corrected” to `[-19, 18]` or
`[-19, 19]`.

This is the **research** wide lane. It is **not** the published `balanced38`
1.2.2 / `libb38` 0.3.3 pair, which is bounded at the i128 shore. The wide lane
is released as a 0.x research preview; its API may change.

## Release status

**Released 0.3.1** (17 December 2026), MIT, as a research preview. 0.3.1 is a
packaging/test-only patch: the BigUint test oracle is embedded at
`tests/support/oracle.rs` so the crate tarball tests are self-contained; no
public API, algorithm or arithmetic behaviour change. 0.3.0 (15 December
2026) added `WideBalanced38::try_gcd` and exactness-preserving fast paths for
multiplication and division; results and primality labels are unchanged from
0.2.0. 0.2.0 (13 December 2026) added the twelve-witness `ProvenPrime` bound
and was a **breaking API release**: `PrimeEvidence` gained
`TwelveWitnessBound`, so exhaustive matches must add the arm. The published
pair stays `balanced38` 1.2.2 / `libb38` 0.3.3; this crate is the native
arbitrary-width lane.

## Properties

- No normal dependencies; the BigUint oracle is test-only and embedded at `tests/support/oracle.rs` so packaged-crate tests are self-contained.
- No `unsafe` code.
- Arbitrary width in the representation and arithmetic.
- `from_i128` / `checked_to_i128` are boundary conversions only; the outgoing
  door returns `None` rather than wrapping.
- Multiplication refuses operands when `min(len(a), len(b))` exceeds
  `MAX_SAFE_OPERAND_DIGITS = 24_877_151_579_211_744` (the derived i64 column
  guard) or the practical policy `MAX_MULTIPLICAND_DIGITS = 4096`.
- Division is Euclidean: `a = b*q + r`, `0 <= r < |b|`.

## API

| Area | Surface |
|---|---|
| Representation | `zero`, `try_from_digits`, `as_digits`, `len`, `is_zero`, `signum`, `from_i128`, `checked_to_i128`, `try_abs`, `Ord` |
| Add/subtract | `try_neg`, `try_add`, `try_sub` |
| Compare | `cmp_signed`, `try_cmp_abs` |
| GCD | `try_gcd` |
| Multiply | `try_mul` |
| Divide | `try_div_rem_euclidean` |
| Modular | `try_rem_euclidean`, `try_add_mod`, `try_sub_mod`, `try_mul_mod`, `try_pow_mod` |
| Primality | `try_primality` and the classification/evidence accessors |

## Text forms

The readable form is the little-endian digit vector:

```rust
use wide_b38::WideBalanced38;

let x = WideBalanced38::from_i128(38);
assert_eq!(x.to_string(), "[0, 1]");
assert_eq!("[0, 1]".parse::<WideBalanced38>().unwrap(), x);
```

The compact `libb38` form is `to_base38_string` / `try_from_base38_str`:
`0-9` → 0–9, `a-z` → 10–35, `_` → 36, `~` → 37; explicit `+`/`-`; most
significant digit first; no leading zeros; `"0"` is the Void.

```rust
let x = WideBalanced38::from_i128(38);
assert_eq!(x.to_base38_string().unwrap(), "+10");
assert_eq!(WideBalanced38::try_from_base38_str("+10").unwrap(), x);
```

The compact form is the **value's** standard base-38 spelling, not the
balanced digit vector. The guards are documented in the API; malformed input
is refused with `ParseError` / `Base38ParseError`.

## Limits

| Limit | Value | Meaning |
|---|---:|---|
| `MAX_SAFE_OPERAND_DIGITS` | `24_877_151_579_211_744` | derived i64 column guard; exact cutoff proved in the separate Lean development |
| `MAX_MULTIPLICAND_DIGITS` | `4096` | practical operand-width policy; the binding limit in practice |

The i64 guard is a correctness boundary, not a performance boundary. The
practical 4096 policy is far inside it. The work meter used by the primality
lane is documented in the project's internal decision log.

## Tests

```sh
cargo test --locked --offline -p wide_b38
```

The crate has 127 integration tests, 33 unit tests and 3 doc tests (163 in
the debug suite), including oracle-backed random/adversarial suites, negative
controls, and the text-form tests. The oracle source is embedded in
`tests/support/oracle.rs`, so the crate tarball tests do not depend on the
unpublished `b38_oracle` crate. The maintainers also run the full workspace
gate before a release.

## Examples

```sh
cargo run --locked --offline -p wide_b38 --example wide_mul
cargo run --locked --offline -p wide_b38 --example divide
cargo run --locked --offline -p wide_b38 --example text_forms
```

`wide_mul` multiplies 100- and 80-digit base-38 numbers; `divide` checks
`a = b*q + r`; `text_forms` round-trips the digit vector and the compact
spelling.

## Contributing

Read `CONTRIBUTING.md` first. The short version: code is welcome; claims need
receipts. Report vulnerabilities privately per `SECURITY.md`, not in a public
issue. Governance is in `GOVERNANCE.md`.

## What this is not

- Not the published `balanced38` / `libb38` crates.
- No Aeneas/Charon refinement of this crate; the code-refinement lane is
  separate.
- The primality result is `ProbablePrime` at/above ψ₁₂, not a proof.
  `ProvenPrime` is the exact case `n = 2`, complete trial division up to
  `37² = 1369`, or the published twelve-witness bound below
  ψ₁₂ = 318,665,857,834,031,151,167,461 (Sorenson & Webster 2017; not Lean, not
  ESTABLISHED).
