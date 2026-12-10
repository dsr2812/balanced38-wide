## What changed

## Why

## Does this change a claim?

- [ ] No — code, tests, or docs only
- [ ] Yes — claim and receipt:

If yes, link the pre-registration and the receipt. A claim change without a
receipt is not merged.

## Receipt

Paste the commands and the tail of the output:

```text
$ cargo test --locked --offline
...
```

- [ ] debug tests
- [ ] release tests
- [ ] examples
- [ ] `cargo doc --no-deps`
- [ ] `cargo package --offline`

## Arithmetic changes

- [ ] oracle comparison included
- [ ] negative control included
- [ ] no `BigUint` substituted for the native lane

## Dependencies

- [ ] no normal dependencies added (the native lane has none)

## Lean

- [ ] no existing theorem weakened, renamed, or deleted
- [ ] not applicable

## Checklist

- [ ] one change, focused diff
- [ ] commits signed off (`git commit -s`)
- [ ] no secrets, no absolute paths
- [ ] docs updated if behavior changed
