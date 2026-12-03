# AGENTS.md

## Purpose

This repository contains only the product-neutral, shallow final-rule
evaluation core. It must remain independently releasable and embeddable by both
Rust and non-Rust hosts through adapters owned outside this repository.

## Boundary

Allowed here:

- bounded typed rule-set validation and compilation;
- exact condition, list-membership, ordered-action and additive-score semantics;
- deterministic outcomes and value-free diagnostics;
- shared cross-language conformance vectors.

Not allowed here:

- feature derivation, historical aggregation, matrices, classifiers, models,
  recommendation logic, calculation orchestration, or other Calculation Unit
  behavior;
- simulation, optimization, test-case management, authoring UI, persistence,
  databases, HTTP, SSE, synchronization, tenancy, authentication, activation,
  rollback, deployment manifests, or telemetry exporters;
- application- or platform-specific names in public contracts.

## Quality

- Keep `#![forbid(unsafe_code)]` binding.
- Reject unsupported versions, malformed typed values, invalid wildcard escapes,
  limit violations, and arithmetic overflow.
- Keep handwritten Rust files below 500 physical lines.
- Preserve the dependency-free default evaluation path where practical. Serde
  is a model codec feature, not an execution dependency.
- Every semantic change requires a versioned conformance-vector change and an
  independently reviewed host-oracle result.
- Do not claim cross-language parity until the same vectors pass in both
  implementations.

Run before handoff:

```text
cargo fmt --all --check
cargo check --all-targets
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo check --no-default-features
```
