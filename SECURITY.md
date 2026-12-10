# Security policy

## Supported versions

`wide_b38` 0.1.x is the current release. It is a 0.x research preview; fixes
land on the main branch.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting on this repository. Do not open
a public issue.

Include:

- the commit or version;
- the exact command and the input;
- what happened and what you expected;
- the impact: panic, wrong result, hang, or excessive work;
- whether the oracle lane agrees.

## Scope

In scope: arithmetic correctness, panics or unbounded memory growth on valid
inputs, parser/display round-trip failures, work-meter and budget behavior,
and supply-chain issues (the crate has no normal dependencies).

Out of scope: speed claims without a benchmark; results computed by the
oracle and attributed to the native lane; theoretical questions about
primality labels; inputs that are not valid canonical balanced base-38.

## Response

Best effort, no SLA. We will confirm receipt, reproduce, and publish an
errata if the report holds. Please do not include secrets or private data in
a report.
