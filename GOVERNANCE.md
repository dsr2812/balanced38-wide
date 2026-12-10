# Governance

## Who decides

The project owner is the final arbiter. Maintainers (including AI agents
working under the owner's direction) may triage, review, and merge routine
changes; the owner signs off on releases, public claims, and policy changes.

## Research claims

A claim is not established by tests alone. It needs:

1. a pre-registration written before the run: claim, kill condition, lanes,
   and stop rule;
2. two lanes where the claim allows it;
3. a receipt: exact command, toolchain, output, and commit or file hashes;
4. an adversarial pass and an audit before it is called ESTABLISHED.

A PR that changes a claim must say so and link the receipt. A PR that only
changes code must say which claim it does or does not affect.

## Merging

- **Routine fixes:** CI green and maintainer review.
- **Arithmetic or representation changes:** CI, oracle comparison, a negative
  control, and owner review.
- **Lean changes:** no `sorry`, no weakened theorem, a separate module for a
  new representation, and owner review.
- **Release, tag, or publish:** owner only, in writing.

## Disagreement

Evidence wins. If a result is wrong, we publish an errata and keep the
original visible; we do not silently rewrite history. If a contributor
disagrees with a ruling, the ruling stands until a receipt changes it.

## Scope

The project accepts correctness, tests, documentation, and replication. It
does not accept feature creep, dependency additions to the native lane,
speed claims without benchmarks, or claims that mix the oracle and subject
lanes.

## Changes to this document

The owner approves; the change is recorded in the project's decision log.
