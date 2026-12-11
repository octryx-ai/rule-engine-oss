# Shallow RuleEngine core contract v1

## Boundary

The core evaluates final, readable rules over values supplied by its caller.
Those values may include outputs produced by a deep Calculation Unit, but the
core never derives, requests, or interprets Calculation Unit internals.

The core has no simulation, authoring, transport, storage, synchronization,
tenant, security, activation, deployment, or telemetry responsibility. An
adapter may compile an authoring system's canonical documents into this typed
artifact, but that adapter is not part of the evaluator.

## Representation decision

Version 1 uses a lossless shallow evaluation artifact instead of interpreting a
producer document directly. It contains only fields that change evaluation:

- rules in evaluation order;
- active state, optional trace name and optional rule number;
- conditions with a technical variable, absence behavior, operator and typed
  value;
- already-resolved technical action values;
- additive integer score contributions and per-variable bounds.

These additive constants are part of the measured final-rule behavior. They do
not derive a model score, execute a scoring pipeline, or assume any Calculation
Unit internals.

Display labels, descriptions, pinned/default presentation flags, source row
identifiers, tenant scope, content hashes, list names and activation metadata
are intentionally outside the evaluator. The host must verify those contracts
before constructing an `Engine`.

The lossless adapter mapping is:

| Canonical input | Core v1 input |
| --- | --- |
| publication references in position order | `RuleSet.rules` in the same order |
| rule `active`, `name`, `number` | same evaluation/trace fields |
| condition variable `techName` | normalized technical `variable` |
| ordinary condition operator and value | `ConditionExpression::Compare` |
| one-variable AND/OR composite | `ConditionExpression::Composite` |
| action entry/text/range | its first technical value, text value or low bound |
| score | exact, integral `i64` points |
| referenced list | `ListRef` plus immutable local `ListMembership` generation |

An adapter must reject a non-integral or out-of-range score rather than truncate
or wrap it. Migration evidence must confirm that accepted producer scores fit
this contract before replacement.

## Evaluation semantics

1. `RuleSet.rules` array order is authoritative. Rules are evaluated in that
   supplied order; rule number does not reorder them.
2. Inactive rules are skipped. A rule with no conditions fires.
3. Conditions within one rule are ANDed and stop at the first failure.
4. Missing and carried-null values both answer `matches_when_absent` before an
   operator runs. Only a key not carried at all enters `unevaluable`.
5. Text comparison is case-insensitive and performs no Unicode normalization.
   Literal equality and entry equality use Java-compatible character-wise
   simple case mapping; substring, prefix, suffix and wildcard matching use
   Unicode default lowercase mapping. Multiple text/entry values are ORed; the
   negative operator negates that combined result. Cross-language vectors must
   include non-ASCII edge cases before host replacement.
6. Unescaped `*`, `?` and `#` select wildcard matching. They mean any run of
   non-line-terminator Unicode scalar values, one non-line-terminator Unicode
   scalar value and one ASCII digit. Backslash escapes only `*`, `?`, `#` and
   backslash. An invalid selected pattern rejects the candidate before
   evaluation. Wildcard `ENDS_WITH_TEXT` preserves the measured non-overlapping
   `find` iteration: for example, pattern `a?` does not end-match `aaa`, because
   the first match consumes positions 0 through 2 and the overlapping suffix is
   not revisited.
7. Decimal comparison is exact and scale-insensitive. Range endpoints are
   inclusive and ordering operators use the low bound, or the high bound when
   low is absent.
8. Entry comparison ignores case. Reference-list membership is supplied by an
   immutable local generation; the core performs no lookup I/O. A referenced
   list missing from that generation fails the complete evaluation, including
   for a negative membership operator; it is never treated as an empty list.
9. Every firing rule is recorded and contributes its scores. Only the first
   firing rule applies actions, even when a later rule writes another variable.
10. Actions never feed values back into later conditions.
11. Scores are summed with checked `i64` arithmetic, then clamped once after all
    rules. Overflow fails the evaluation; it never wraps.
12. Score outputs are applied after action outputs and replace the same output
    variable while preserving its original output position. New score outputs
    follow in the order their variables first contributed a score.
13. Action targets must be unique within a rule after technical-name
    normalization. Repeated score targets remain valid contributions and are
    accumulated. Numeric ranges with a low bound greater than their high bound
    and score bounds with `min > max` are rejected before activation.

Rule traces expose stable `inactive`, `condition_not_matched` and `fired` codes,
the failed zero-based condition index, whether that rule applied the one action
set, and the firing rule's normalized score contributions. Human-readable
explanations are adapter/UI concerns and are not part of the core contract.

Point 9 follows the current executable host evaluator and its test oracle. A
producer-side comment that describes an early stop without scores conflicts
with that executable behavior; the early stop is not part of v1 unless shared
cross-language vectors are deliberately revised.

## Bounds

`Limits::default()` defines the v1 safety profile: 4,096 rules, 256 conditions
per rule, 64 actions and 64 scores per rule, 64 composite terms, 256 values per
condition, 4,096 transaction values, 128-byte technical names, 512-byte trace
names, 4,096-byte values, 32 MiB aggregate rule/transaction text, 128 decimal
digits and absolute decimal exponent 128.

Custom limits may only tighten those maxima. `Engine::new` rejects a limit
profile that widens any v1 bound, so two hosts cannot both claim v1 while
accepting differently unbounded artifacts.

`Engine::new` checks all rule content before retaining a compiled candidate.
`Engine::transaction` bounds runtime values. A JSON, FFI or other host adapter
must additionally bound its incoming frame before decoding, because the core
accepts already-decoded Rust values and cannot retroactively bound allocations
made by the host parser.

## Typed inputs (additive API)

`Engine::transaction_values` accepts `InputValue` instead of text and changes
no decision of contract v1. `InputValue::Text` is the existing text path.
`InputValue::Number` and `InputValue::Both { text, number }` carry a `Number`
that the host built with `Number::parse`, `Number::from_i64` or
`Number::from_f64`; the core parses no text for them, and a `Number` from
`from_f64` is the exact decimal of the shortest round-trip form of that `f64`.

1. A pure `InputValue::Number` is refused with a `TransactionError` when an
   active rule reads that variable as text. `Engine::variables` reports that
   reading as `Usage { text, number }` over the conditions of the active
   rules, so a host passes `Number` only for variables with `Usage.text ==
   false` and `Text` or `Both` otherwise. No text operator interprets a number.
2. Text comparison, entry comparison, list membership and the empty operators
   read the text of a value; the `*_NUMBER` operators read its number. `Both`
   supplies each reading separately, and the core never derives one from the
   other.
3. The transaction bounds are unchanged. Byte limits count the canonical plain
   notation of a `Number`; the decimal limits count the digits and exponent of
   the text the `Number` was built from. A carried null stays a carried null.

## Compiled reference lists and wildcard mode (additive API)

Hosts may stage immutable reference lists through `CompiledList` and
`CompiledLists` (which implements `ListMembership`) using an explicit
`ListMatchMode`:

- `exact` (default): byte-for-byte equality; wildcard characters are literals.
- `exact_ignore_case`: Java-compatible simple case-insensitive equality;
  wildcard characters are literals.
- `wildcard`: plain entries match with case-insensitive exact equality first,
  followed by entries containing unescaped `*`, `?` or `#` using the exact v1
  wildcard semantics of `EQUALS_TEXT` (non-line-terminator `*`/`?`, ASCII digit
  `#`, backslash escaping only for `*`, `?`, `#`, `\`, Unicode default lowercase
  mapping).

`ListLimits::default()` enforces 50,000 entries, 2,048 wildcard patterns,
4,096-byte entries and 32 MiB total text per list. Wider limits and invalid
wildcard escapes fail closed at list compilation time.

## Conformance

`conformance/v1.json` is the language-independent positive corpus. Rust executes
it in `tests/conformance.rs`. Replacement is not certified until the existing
host evaluator or its adapter executes the identical corpus and agrees on
outputs, firing order, fired ordinals, unevaluable variables and every
structured trace field. The host
adapter must also prove the stricter fail-closed rules for absent lists,
unsupported versions and variants, invalid ranges, ambiguous action targets and
score overflow. Adversarial vectors for every one-over-limit and malformed-wire
case remain required before a host adapter can be considered release-ready.
