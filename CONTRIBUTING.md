# Contributing to `wide_b38`

Thanks for looking. This is a research crate, not a product: the aim is
correctness with evidence, not features or speed. The short version:

**Code is welcome. Claims need receipts.**

## What this crate is

`wide_b38` is the native arbitrary-width balanced base-38 lane of the
BALANCED38 family. Version 0.1.0 is released as a research preview; the API
may change. The published `balanced38` / `libb38` pair is a different,
`i128`-bounded lane; do not confuse them.

## What is welcome

- Bug reports with a minimal reproduction.
- Counterexamples to a stated claim (use the counterexample template).
- Tests, especially adversarial cases and oracle comparisons.
- Documentation fixes and examples.
- Independent replications of a receipt: run it yourself and report the exact
  command and output.
- Small, focused fixes.

## What needs a conversation first

Open an issue before writing code if you want to:

- change arithmetic, representation, or the public API;
- add a dependency (the native lane has none, by design);
- touch the Lean model or a theorem;
- change a claim, a label, or a receipt;
- add a benchmark or a speed claim.

## What is not accepted

- Substituting `BigUint` (or any other bignum) for `WideBalanced38` and
  attributing the result to the native lane. The oracle is test-only and
  code-disjoint.
- Adding normal dependencies to `wide_b38`.
- Weakening, renaming, or deleting an existing Lean theorem.
- "Fixing" the asymmetric digit alphabet `{−18..−1, 0, +1..+19}`; the
  asymmetry is load-bearing.
- Editing a historical result or receipt. Corrections go in a new errata
  file.
- Calling a `ProbablePrime` result "prime", or claiming a proof from tests.
- A speed claim without a benchmark and the machine/toolchain.
- Large AI-generated PRs with no tests and no receipt.

## Reporting a bug

Use the bug template and include:

1. the exact command;
2. `rustc --version` and `cargo --version`;
3. the smallest input that shows the problem;
4. expected and actual output;
5. the commit or version.

If the bug is a wrong arithmetic result, say whether you checked the
`b38_oracle` lane. A difference between the native lane and the oracle is a
serious report; a difference between your expectation and both lanes is
usually a documentation issue.

## Reporting a counterexample

Use the counterexample template. Quote the claim and its receipt, give the
value, the command, and the output. A counterexample is a gift: if it holds,
we publish an errata and credit you. If it does not, we show the run that
refutes it.

## Pull requests

- One change per PR. Small is better.
- From the crate directory, run the checks and paste the tail of the output:

  ```sh
  cargo test --locked --offline
  cargo test --locked --offline --release
  cargo run --example wide_mul
  cargo run --example divide
  cargo run --example text_forms
  cargo doc --no-deps
  cargo package --offline
  ```

  The full suite is about 8–9 minutes on the reference machine. Say whether
  you ran it or only a fast subset.
- For an arithmetic change, include an oracle comparison and a negative
  control (a case that must fail).
- Sign off your commits with `git commit -s` (Developer Certificate of
  Origin). There is no CLA.
- Keep the diff focused; do not reformat unrelated code.

## The two-lane rule

The native lane (`wide_b38`) and the oracle lane (embedded at
`tests/support/oracle.rs`; standalone `b38_oracle` source in `oracle/` or the
sibling crate) stay code-disjoint. Do not share helpers, traits, or conversions that would let
one compute the other's answer. A test may call both; the implementations
must not call each other.

## Labels and response

Maintainers label issues `bug`, `claim`, `needs-receipt`, `owner-decision`,
or `good-first-issue`. Response is best effort; there is no SLA. A claim or
counterexample gets priority over a feature request.

## Security

Do not open a public issue for a vulnerability. See `SECURITY.md`.

## License

MIT. By contributing, you agree your contribution is licensed under MIT and
that you have the right to submit it. AI-assisted contributions are allowed;
disclose the tool if it matters, but the receipt is the test.
