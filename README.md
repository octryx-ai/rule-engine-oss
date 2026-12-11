# Canonical Rule Engine

This repository is the complete independently buildable final-rule module. The
root package is the pure product-neutral library; `runner/` is the bounded JSONL
process adapter used by non-Rust hosts. Hosts consume a released binary and do
not compile this workspace as part of their own build.

## Verification

```text
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo test --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo check --package canonical-rule-engine --no-default-features --locked
```

## Native release package

`scripts/package-runner.sh` builds the locked release runner for the current
Rust host target and writes an ignored `dist/` ZIP plus a ZIP checksum. The ZIP
contains the target-named executable, the shared v1 conformance corpus and
`manifest.json`. The manifest is
derived from the built runner's handshake and records engine, contract, rule
schema, adapter protocol, core release, Rust target and binary SHA-256.

Run the script twice from identical sources and toolchain to verify that both
the package and its checksum are reproducible. Cross-platform releases run the
same script natively on each supported target; it deliberately refuses to label
a cross-compiled binary as a native package it cannot execute and inspect.

The exact boundary between these integrity controls and still-unavailable
trusted signing, provenance and revocation is recorded in
[`docs/release-trust.md`](docs/release-trust.md).

This repository contains one deliberately shallow final-rule evaluator written
in Rust. It consumes values that upstream calculation has already produced and
applies ordered conditions, immutable list membership, actions, and additive
rule scores.

The additive scores are fixed contributions of firing final rules, not model
scoring or a Calculation Unit pipeline.

It is not a calculation unit. It does not derive features or aggregates, run
matrices, classifiers or models, orchestrate calculation steps, make
recommendations, simulate traffic, persist rules, synchronize snapshots, or
activate deployments.

The intended ownership boundary is:

- this repository owns the product-neutral evaluation core and its conformance
  vectors;
- an authoring application maps its canonical rule documents into the shallow
  typed input and may retain its old evaluator only in tests as a parity oracle;
- a runtime platform embeds the Rust crate directly and owns synchronization,
  immutable generations, activation, rollback, and telemetry outside this
  crate.

The public model is a shallow evaluation artifact, not a second rule language.
Its fields are exactly those that affect evaluation. Display metadata, tenant
scope, transport envelopes, digests, and lifecycle state stay outside.

The evaluator fails closed when a referenced list is absent, schema or value
variants are unknown, bounds are exceeded, ranges are invalid, action targets
are ambiguous, or score arithmetic overflows. Its traces contain stable codes
and indexes rather than UI prose.

## Typed inputs

`Engine::transaction` keeps taking text values and behaves exactly as before.
`Engine::transaction_values` is the additive typed variant of the same bounded
transaction:

- `Number` is an exact decimal built by `Number::parse`, `Number::from_i64` or
  `Number::from_f64`. `from_f64` takes the shortest round-trip form of an `f64`
  and refuses `NaN`, `±inf` and every value outside the v1 decimal envelope.
  `Number::to_plain_string` writes the canonical plain notation.
- `InputValue::Text` is today's text, `InputValue::Number` is a number only and
  `InputValue::Both { text, number }` is both as supplied by the host. The
  engine parses no text for `Number` and `Both`.
- `Engine::variables` reports, per normalized technical variable, how the
  conditions of the active rules read it: `Usage { text, number }`.

A pure `InputValue::Number` is refused for a variable that an active rule reads
as text, so a text operator never interprets a number. A host that wants
identical decisions therefore passes `Number` only for variables whose
`Usage.text` is `false`, and `Text` or `Both` otherwise.

The transaction bounds are unchanged. Byte limits count the canonical plain
notation of a `Number`; the decimal limits count the digits and exponent of the
text a `Number` was built from.

## Compiled lists and wildcard lists

`CompiledList` and `CompiledLists` provide a bounded, immutable, zero-dependency
`ListMembership` implementation with three explicit matching modes
(`ListMatchMode`):

- `Exact` (default): exact string equality; `*`, `?`, `#` stay literal.
- `ExactIgnoreCase`: Java-compatible simple case-insensitive equality (`O(1)`
  bucketed lookup); `*`, `?`, `#` stay literal.
- `Wildcard`: case-insensitive exact literals in an `O(1)` lookup table plus
  bounded wildcard patterns (`*`, `?`, `#` and backslash escaping with the same
  semantics as `EQUALS_TEXT`). Invalid escapes fail closed at compile time.

`CompiledList::first_match` and `CompiledLists::first_match` return the exact
matching entry or wildcard pattern for list testing and rule-trace diagnostics.
`ListLimits::default()` caps each list at 50,000 entries, 2,048 wildcard
patterns, 4,096 bytes per entry and 32 MiB total text, and rejects wider limits.

## License

Apache License, Version 2.0. See `LICENSE` and `NOTICE`.
