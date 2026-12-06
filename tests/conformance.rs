use std::collections::{BTreeMap, BTreeSet};

use canonical_rule_engine::{
    Engine, InputValue, Limits, ListMembership, Number, RuleSet, RuleTrace, TraceCode, Usage,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Corpus {
    schema_version: u16,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Case {
    name: String,
    rule_set: RuleSet,
    transaction: Vec<TransactionEntry>,
    lists: Vec<ListFixture>,
    expected: Expected,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TransactionEntry {
    variable: String,
    value: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListFixture {
    id: u64,
    values: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Expected {
    outputs: BTreeMap<String, String>,
    fired: Vec<Option<String>>,
    fired_ordinals: Vec<usize>,
    unevaluable: BTreeSet<String>,
    traces: Vec<RuleTrace>,
}

struct Lists(BTreeMap<u64, Vec<String>>);

impl ListMembership for Lists {
    fn has_list(&self, list_id: u64) -> bool {
        self.0.contains_key(&list_id)
    }

    fn contains(&self, list_id: u64, value: &str) -> bool {
        self.0
            .get(&list_id)
            .is_some_and(|values| values.iter().any(|candidate| candidate == value))
    }
}

#[test]
fn shared_v1_vectors() {
    let corpus: Corpus = serde_json::from_str(include_str!("../conformance/v1.json"))
        .expect("v1 conformance corpus must be valid JSON");
    assert_eq!(corpus.schema_version, 1);
    assert!(!corpus.cases.is_empty());

    for case in corpus.cases {
        let engine = Engine::new(case.rule_set, Limits::default())
            .unwrap_or_else(|error| panic!("{}: engine build failed: {error}", case.name));
        let transaction = engine
            .transaction(
                case.transaction
                    .into_iter()
                    .map(|entry| (entry.variable, entry.value))
                    .collect(),
            )
            .unwrap_or_else(|error| panic!("{}: transaction failed: {error}", case.name));
        let lists = Lists(
            case.lists
                .into_iter()
                .map(|list| (list.id, list.values))
                .collect(),
        );
        let outcome = engine
            .evaluate(&transaction, &lists)
            .unwrap_or_else(|error| panic!("{}: evaluation failed: {error}", case.name));

        let outputs: BTreeMap<_, _> = outcome
            .outputs
            .iter()
            .filter_map(|output| {
                output
                    .value
                    .as_ref()
                    .map(|value| (output.variable.clone(), value.clone()))
            })
            .collect();
        let fired_ordinals: Vec<_> = outcome
            .traces
            .iter()
            .filter(|trace| trace.code == TraceCode::Fired)
            .map(|trace| trace.ordinal)
            .collect();

        assert_eq!(outputs, case.expected.outputs, "{}: outputs", case.name);
        assert_eq!(outcome.fired, case.expected.fired, "{}: fired", case.name);
        assert_eq!(
            fired_ordinals, case.expected.fired_ordinals,
            "{}: fired ordinals",
            case.name
        );
        assert_eq!(
            outcome.unevaluable, case.expected.unevaluable,
            "{}: unevaluable",
            case.name
        );
        assert_eq!(
            outcome.traces, case.expected.traces,
            "{}: traces",
            case.name
        );
    }
}

#[test]
fn typed_numbers_reproduce_every_v1_vector() {
    let corpus: Corpus = serde_json::from_str(include_str!("../conformance/v1.json"))
        .expect("v1 conformance corpus must be valid JSON");
    let mut typed_values = 0_usize;

    for case in corpus.cases {
        let engine = Engine::new(case.rule_set, Limits::default())
            .unwrap_or_else(|error| panic!("{}: engine build failed: {error}", case.name));
        let lists = Lists(
            case.lists
                .into_iter()
                .map(|list| (list.id, list.values))
                .collect(),
        );
        let entries: Vec<(String, Option<String>)> = case
            .transaction
            .into_iter()
            .map(|entry| (entry.variable, entry.value))
            .collect();

        let text_transaction = engine
            .transaction(entries.clone())
            .unwrap_or_else(|error| panic!("{}: transaction failed: {error}", case.name));
        let expected = engine
            .evaluate(&text_transaction, &lists)
            .unwrap_or_else(|error| panic!("{}: evaluation failed: {error}", case.name));

        let usage: BTreeMap<String, Usage> = engine
            .variables()
            .map(|(variable, usage)| (variable.to_owned(), usage))
            .collect();
        let mut numbers = Vec::with_capacity(entries.len());
        let mut both = Vec::with_capacity(entries.len());
        for (variable, value) in entries {
            let Some(text) = value else {
                numbers.push((variable.clone(), None));
                both.push((variable, None));
                continue;
            };
            let reads_text = usage
                .get(&variable.to_uppercase())
                .is_some_and(|usage| usage.text);
            let parsed = Number::parse(&text).ok();
            let number_entry = match (&parsed, reads_text) {
                (Some(number), false) => {
                    typed_values += 1;
                    InputValue::Number(number.clone())
                }
                _ => InputValue::Text(text.clone()),
            };
            let both_entry = match parsed {
                Some(number) => InputValue::Both {
                    text: text.clone(),
                    number,
                },
                None => InputValue::Text(text.clone()),
            };
            numbers.push((variable.clone(), Some(number_entry)));
            both.push((variable, Some(both_entry)));
        }

        for (label, typed) in [("number", numbers), ("both", both)] {
            let transaction = engine.transaction_values(typed).unwrap_or_else(|error| {
                panic!("{}: {label} transaction failed: {error}", case.name)
            });
            let outcome = engine
                .evaluate(&transaction, &lists)
                .unwrap_or_else(|error| {
                    panic!("{}: {label} evaluation failed: {error}", case.name)
                });
            assert_eq!(outcome, expected, "{}: {label} outcome", case.name);
        }
    }

    assert!(
        typed_values > 0,
        "the corpus must exercise at least one pure number input"
    );
}

#[test]
fn v1_json_rejects_unknown_fields_and_variants() {
    let unknown_field = r#"{
        "schema_version": 1,
        "rules": [],
        "score_bounds": {},
        "unexpected": true
    }"#;
    assert!(serde_json::from_str::<RuleSet>(unknown_field).is_err());

    let unknown_value_field = r#"{
        "schema_version": 1,
        "rules": [{
            "name": "strict",
            "number": null,
            "active": true,
            "conditions": [{
                "variable": "V",
                "matches_when_absent": false,
                "expression": {
                    "kind": "compare",
                    "operator": "EQUALS_TEXT",
                    "value": {"kind": "text", "values": ["x"], "extra": 1}
                }
            }],
            "actions": [],
            "scores": []
        }],
        "score_bounds": {}
    }"#;
    assert!(serde_json::from_str::<RuleSet>(unknown_value_field).is_err());
}

#[test]
fn custom_limits_can_only_tighten_v1() {
    let empty = || RuleSet {
        schema_version: 1,
        rules: Vec::new(),
        score_bounds: BTreeMap::new(),
    };
    let tighter = Limits {
        max_rules: 1,
        ..Limits::default()
    };
    assert!(Engine::new(empty(), tighter).is_ok());

    let looser = Limits {
        max_rules: Limits::default().max_rules + 1,
        ..Limits::default()
    };
    assert!(Engine::new(empty(), looser).is_err());
}
