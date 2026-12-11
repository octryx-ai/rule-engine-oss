use std::collections::HashMap;

use super::{Generation, MAX_GENERATIONS, handle, serialize_outcome};

struct BrokenSerialization;

impl serde::Serialize for BrokenSerialization {
    fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        Err(serde::ser::Error::custom(
            "controlled serialization failure",
        ))
    }
}

fn response(input: &serde_json::Value) -> serde_json::Value {
    serde_json::to_value(handle(
        &serde_json::to_vec(&input).expect("test request must encode"),
        &mut HashMap::<String, Generation>::new(),
    ))
    .expect("test response must encode")
}

#[test]
fn unknown_protocol_versions_fail_closed() {
    let result = response(&serde_json::json!({
        "operation": "release",
        "protocol_version": 2,
        "handle": "candidate"
    }));
    assert_eq!(result["status"], "error");
    assert_eq!(result["error"]["code"], "unsupported_protocol_version");
}

#[test]
fn handshake_pins_the_engine_contract_and_core_release() {
    let result = response(&serde_json::json!({
        "operation": "handshake",
        "protocol_version": 1
    }));
    assert_eq!(result["status"], "ok");
    assert_eq!(result["value"]["protocol_version"], 1);
    assert_eq!(result["value"]["engine_id"], "canonical-final-rule");
    assert_eq!(result["value"]["engine_contract_version"], 1);
    assert_eq!(result["value"]["rule_schema_version"], 1);
    assert_eq!(
        result["value"]["core_release_id"],
        "canonical-rule-engine/0.2.0"
    );
}

#[test]
fn unknown_wire_fields_are_rejected() {
    let result = response(&serde_json::json!({
        "operation": "release",
        "protocol_version": 1,
        "handle": "candidate",
        "unexpected": true
    }));
    assert_eq!(result["status"], "error");
    assert_eq!(result["error"]["code"], "invalid_json");
}

#[test]
fn outcome_serialization_failure_is_a_structured_error() {
    let result = serde_json::to_value(serialize_outcome(BrokenSerialization))
        .expect("error response must encode");
    assert_eq!(result["status"], "error");
    assert_eq!(result["error"]["phase"], "wire");
    assert_eq!(result["error"]["code"], "outcome_serialization_failed");
}

#[test]
fn referenced_lists_must_be_materialized() {
    let mut generations = HashMap::<String, Generation>::new();
    let compile = serde_json::json!({
        "operation": "compile",
        "protocol_version": 1,
        "handle": "candidate",
        "rule_set": {
            "schema_version": 1,
            "rules": [{
                "name": "list",
                "number": 1,
                "active": true,
                "conditions": [{
                    "variable": "V",
                    "matches_when_absent": false,
                    "expression": {
                        "kind": "compare",
                        "operator": "ELEMENT_OF_LIST",
                        "value": {"kind": "list_ref", "list_id": 41}
                    }
                }],
                "actions": [],
                "scores": []
            }],
            "score_bounds": {}
        },
        "lists": []
    });
    let compiled = handle(
        &serde_json::to_vec(&compile).expect("compile request must encode"),
        &mut generations,
    );
    let compiled = serde_json::to_value(compiled).expect("compile response must encode");
    assert_eq!(compiled["status"], "ok");

    let evaluate = serde_json::json!({
        "operation": "evaluate",
        "protocol_version": 1,
        "handle": "candidate",
        "transaction": [{"variable": "V", "value": "member"}]
    });
    let result = handle(
        &serde_json::to_vec(&evaluate).expect("evaluation request must encode"),
        &mut generations,
    );
    let result = serde_json::to_value(result).expect("evaluation response must encode");
    assert_eq!(result["status"], "error");
    assert_eq!(result["error"]["code"], "missing_list");
}

#[test]
fn generation_limit_accepts_the_boundary_and_rejects_the_next_handle() {
    let mut generations = HashMap::<String, Generation>::new();
    let request = |handle: String| {
        serde_json::json!({
            "operation": "compile",
            "protocol_version": 1,
            "handle": handle,
            "rule_set": {
                "schema_version": 1,
                "rules": [],
                "score_bounds": {}
            },
            "lists": []
        })
    };
    for index in 0..MAX_GENERATIONS {
        let compile = request(format!("candidate-{index}"));
        let result = handle(
            &serde_json::to_vec(&compile).expect("compile request must encode"),
            &mut generations,
        );
        let result = serde_json::to_value(result).expect("compile response must encode");
        assert_eq!(result["status"], "ok");
    }
    assert_eq!(generations.len(), MAX_GENERATIONS);

    let replacement = request("candidate-0".to_owned());
    let replacement = handle(
        &serde_json::to_vec(&replacement).expect("replacement must encode"),
        &mut generations,
    );
    let replacement = serde_json::to_value(replacement).expect("replacement response must encode");
    assert_eq!(replacement["status"], "ok");
    assert_eq!(generations.len(), MAX_GENERATIONS);

    let over_limit = request("one-too-many".to_owned());
    let over_limit = handle(
        &serde_json::to_vec(&over_limit).expect("over-limit request must encode"),
        &mut generations,
    );
    let over_limit = serde_json::to_value(over_limit).expect("over-limit response must encode");
    assert_eq!(over_limit["status"], "error");
    assert_eq!(over_limit["error"]["code"], "generation_limit_exceeded");
    assert_eq!(generations.len(), MAX_GENERATIONS);
}

#[test]
fn wildcard_lists_evaluate_and_invalid_escapes_fail_closed_at_compile() {
    let mut generations = HashMap::<String, Generation>::new();
    let compile = serde_json::json!({
        "operation": "compile",
        "protocol_version": 1,
        "handle": "wc-list",
        "rule_set": {
            "schema_version": 1,
            "rules": [{
                "name": "pattern-list-block",
                "number": 1,
                "active": true,
                "conditions": [{
                    "variable": "MERCHANT",
                    "matches_when_absent": false,
                    "expression": {
                        "kind": "compare",
                        "operator": "ELEMENT_OF_LIST",
                        "value": {"kind": "list_ref", "list_id": 7001}
                    }
                }],
                "actions": [{"variable": "ACTION", "value": "decline"}],
                "scores": []
            }],
            "score_bounds": {}
        },
        "lists": [{
            "id": 7001,
            "match_mode": "wildcard",
            "values": ["example corp., ltd.", "northstar*", "*sample phrase*"]
        }]
    });
    let compiled = serde_json::to_value(handle(
        &serde_json::to_vec(&compile).expect("compile request must encode"),
        &mut generations,
    ))
    .expect("compile response must encode");
    assert_eq!(compiled["status"], "ok");

    let hit = serde_json::to_value(handle(
        &serde_json::to_vec(&serde_json::json!({
            "operation": "evaluate",
            "protocol_version": 1,
            "handle": "wc-list",
            "transaction": [{"variable": "MERCHANT", "value": "Northstar Market"}]
        }))
        .expect("eval request must encode"),
        &mut generations,
    ))
    .expect("eval response must encode");
    assert_eq!(hit["status"], "ok");
    assert_eq!(
        hit["value"]["fired"],
        serde_json::json!(["pattern-list-block"])
    );
    assert_eq!(
        hit["value"]["outputs"],
        serde_json::json!([{"variable": "ACTION", "value": "decline"}])
    );

    let bad = serde_json::to_value(handle(
        &serde_json::to_vec(&serde_json::json!({
            "operation": "compile",
            "protocol_version": 1,
            "handle": "wc-bad",
            "rule_set": {
                "schema_version": 1,
                "rules": [],
                "score_bounds": {}
            },
            "lists": [{
                "id": 7002,
                "match_mode": "wildcard",
                "values": ["bad*\\d"]
            }]
        }))
        .expect("bad compile request must encode"),
        &mut generations,
    ))
    .expect("bad compile response must encode");
    assert_eq!(bad["status"], "error");
    assert_eq!(bad["error"]["phase"], "compile");
    assert_eq!(bad["error"]["code"], "invalidwildcard");
    assert_eq!(bad["error"]["path"], "lists[0].entries[0]");
}
