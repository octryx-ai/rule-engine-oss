use std::collections::BTreeMap;

use canonical_rule_engine::{
    Action, CompositeMode, Condition, ConditionExpression, ConditionTerm, ConditionValue,
    EmptyLists, Engine, EvaluationError, Limits, ListMembership, NumberRange, Operator, Rule,
    RuleSet, SCHEMA_VERSION, Score, ScoreBounds, TraceCode,
};

#[test]
fn exported_identity_is_stable_and_release_pinnable() {
    assert_eq!(canonical_rule_engine::ENGINE_ID, "canonical-final-rule");
    assert_eq!(canonical_rule_engine::ENGINE_CONTRACT_VERSION, 1);
    assert_eq!(
        canonical_rule_engine::CORE_RELEASE_ID,
        "canonical-rule-engine/0.2.0"
    );
}

fn rule(name: &str, conditions: Vec<Condition>) -> Rule {
    Rule {
        name: Some(name.to_owned()),
        number: None,
        active: true,
        shadow_only: false,
        conditions,
        actions: vec![Action {
            variable: "OUT".to_owned(),
            value: Some("yes".to_owned()),
        }],
        scores: Vec::new(),
    }
}

#[test]
fn shadow_only_rule_records_trace_without_applying_actions_or_scores() {
    let mut shadow = rule("observe-only", Vec::new());
    shadow.shadow_only = true;
    shadow.actions = vec![Action {
        variable: "OUT".to_owned(),
        value: Some("blocked".to_owned()),
    }];
    let mut enforced = rule("real-decision", Vec::new());
    enforced.actions = vec![Action {
        variable: "OUT".to_owned(),
        value: Some("allowed".to_owned()),
    }];

    let engine = Engine::new(rule_set(vec![shadow, enforced]), Limits::default()).unwrap();
    let tx = engine.transaction(Vec::new()).unwrap();
    let outcome = engine.evaluate(&tx, &EmptyLists).unwrap();

    assert_eq!(outcome.output("OUT"), Some("allowed"));
    assert_eq!(outcome.traces[0].code, TraceCode::ShadowFired);
    assert!(!outcome.traces[0].actions_applied);
    assert_eq!(outcome.traces[1].code, TraceCode::Fired);
    assert!(outcome.traces[1].actions_applied);
}

fn rule_set(rules: Vec<Rule>) -> RuleSet {

    RuleSet {
        schema_version: SCHEMA_VERSION,
        rules,
        score_bounds: BTreeMap::new(),
    }
}

fn compare(variable: &str, operator: Operator, value: ConditionValue) -> Condition {
    Condition {
        variable: variable.to_owned(),
        matches_when_absent: false,
        expression: ConditionExpression::Compare { operator, value },
    }
}

fn text(operator: Operator, values: &[&str]) -> Condition {
    compare(
        "V",
        operator,
        ConditionValue::Text {
            values: values.iter().map(|value| (*value).to_owned()).collect(),
        },
    )
}

fn number(operator: Operator, low: &str, high: &str) -> Condition {
    compare(
        "V",
        operator,
        ConditionValue::Number {
            ranges: vec![NumberRange {
                low: Some(low.to_owned()),
                high: Some(high.to_owned()),
            }],
        },
    )
}

fn fires(condition: Condition, value: Option<&str>) -> bool {
    let engine = Engine::new(
        rule_set(vec![rule("rule", vec![condition])]),
        Limits::default(),
    )
    .expect("test rule must compile");
    let transaction = engine
        .transaction(vec![("v".to_owned(), value.map(str::to_owned))])
        .expect("test transaction must compile");
    !engine
        .evaluate(&transaction, &EmptyLists)
        .expect("test evaluation must succeed")
        .fired
        .is_empty()
}

struct OneList;

impl ListMembership for OneList {
    fn has_list(&self, list_id: u64) -> bool {
        list_id == 17
    }

    fn contains(&self, list_id: u64, value: &str) -> bool {
        list_id == 17 && value == "member"
    }
}

#[test]
fn all_text_operators_are_case_insensitive() {
    assert!(fires(text(Operator::EqualsText, &["ABC"]), Some("abc")));
    assert!(fires(
        text(Operator::NotEqualsText, &["ABC"]),
        Some("different")
    ));
    assert!(fires(
        text(Operator::ContainsText, &["WORLD"]),
        Some("hello world")
    ));
    assert!(fires(
        text(Operator::NotContainsText, &["WORLD"]),
        Some("hello")
    ));
    assert!(fires(
        text(Operator::StartsWithText, &["HELLO"]),
        Some("hello world")
    ));
    assert!(fires(
        text(Operator::NotStartsWithText, &["WORLD"]),
        Some("hello world")
    ));
    assert!(fires(
        text(Operator::EndsWithText, &["WORLD"]),
        Some("hello world")
    ));
    assert!(fires(
        text(Operator::NotEndsWithText, &["HELLO"]),
        Some("hello world")
    ));
}

#[test]
fn text_values_are_or_before_a_negative_operator_is_applied() {
    assert!(fires(text(Operator::EqualsText, &["A", "B"]), Some("b")));
    assert!(!fires(
        text(Operator::NotEqualsText, &["A", "B"]),
        Some("b")
    ));
}

#[test]
fn empty_operators_distinguish_empty_from_whitespace_and_absence() {
    assert!(fires(
        compare("V", Operator::IsEmptyText, ConditionValue::None),
        Some("")
    ));
    assert!(!fires(
        compare("V", Operator::IsEmptyText, ConditionValue::None),
        Some(" ")
    ));
    assert!(fires(
        compare("V", Operator::IsNotEmptyText, ConditionValue::None),
        Some(" ")
    ));
    assert!(!fires(
        compare("V", Operator::IsEmptyList, ConditionValue::None),
        None
    ));
}

#[test]
fn number_operators_use_exact_decimal_ordering() {
    assert!(fires(
        number(Operator::EqualsNumber, "1.0", "1.0"),
        Some("1.00")
    ));
    assert!(fires(
        number(Operator::NotEqualsNumber, "2", "2"),
        Some("1")
    ));
    assert!(fires(number(Operator::LessThanNumber, "2", "2"), Some("1")));
    assert!(fires(
        number(Operator::LessThanOrEqualNumber, "1", "1"),
        Some("1")
    ));
    assert!(fires(
        number(Operator::GreaterThanNumber, "1", "1"),
        Some("2")
    ));
    assert!(fires(
        number(Operator::GreaterThanOrEqualNumber, "1", "1"),
        Some("1")
    ));
}

#[test]
fn numeric_ranges_are_inclusive_and_negatable() {
    assert!(fires(
        number(Operator::ElementOfNumber, "10", "20"),
        Some("10")
    ));
    assert!(fires(
        number(Operator::ElementOfNumber, "10", "20"),
        Some("20")
    ));
    assert!(fires(
        number(Operator::NotElementOfNumber, "10", "20"),
        Some("21")
    ));
}

#[test]
fn entry_and_reference_list_operators_match_the_existing_contract() {
    let entries = ConditionValue::Entries {
        values: vec!["A".to_owned(), "B".to_owned()],
    };
    assert!(fires(
        compare("V", Operator::ElementOfList, entries.clone()),
        Some("b")
    ));
    assert!(fires(
        compare("V", Operator::NotElementOfList, entries.clone()),
        Some("c")
    ));
    assert!(fires(
        compare("V", Operator::EqualsOption, entries),
        Some("A")
    ));

    let condition = compare(
        "V",
        Operator::EqualsText,
        ConditionValue::ListRef { list_id: 17 },
    );
    let engine = Engine::new(
        rule_set(vec![rule("list", vec![condition])]),
        Limits::default(),
    )
    .expect("list rule must compile");
    let transaction = engine
        .transaction(vec![("V".to_owned(), Some("member".to_owned()))])
        .expect("transaction must compile");
    let outcome = engine
        .evaluate(&transaction, &OneList)
        .expect("list evaluation must succeed");
    assert_eq!(outcome.fired, vec![Some("list".to_owned())]);
}

#[test]
fn composite_terms_share_one_variable_and_short_circuit_by_mode() {
    let terms = vec![
        ConditionTerm {
            operator: Operator::LessThanNumber,
            value: ConditionValue::Number {
                ranges: vec![NumberRange {
                    low: Some("1".to_owned()),
                    high: Some("1".to_owned()),
                }],
            },
        },
        ConditionTerm {
            operator: Operator::GreaterThanNumber,
            value: ConditionValue::Number {
                ranges: vec![NumberRange {
                    low: Some("100".to_owned()),
                    high: Some("100".to_owned()),
                }],
            },
        },
    ];
    let any = Condition {
        variable: "V".to_owned(),
        matches_when_absent: false,
        expression: ConditionExpression::Composite {
            mode: CompositeMode::Any,
            terms: terms.clone(),
        },
    };
    let all = Condition {
        variable: "V".to_owned(),
        matches_when_absent: false,
        expression: ConditionExpression::Composite {
            mode: CompositeMode::All,
            terms,
        },
    };
    assert!(fires(any, Some("500")));
    assert!(!fires(all, Some("500")));
}

#[test]
fn only_first_firing_rule_acts_but_all_firing_rules_score() {
    let mut first = rule("first", Vec::new());
    first.actions[0].value = Some("one".to_owned());
    first.scores.push(Score {
        variable: "RISK".to_owned(),
        points: 80,
    });
    let mut second = rule("second", Vec::new());
    second.actions[0].variable = "OTHER".to_owned();
    second.actions[0].value = Some("two".to_owned());
    second.scores.push(Score {
        variable: "risk".to_owned(),
        points: 80,
    });
    let mut rules = rule_set(vec![first, second]);
    rules.score_bounds.insert(
        "RISK".to_owned(),
        ScoreBounds {
            min: Some(0),
            max: Some(100),
        },
    );

    let engine = Engine::new(rules, Limits::default()).expect("rules must compile");
    let transaction = engine
        .transaction(Vec::new())
        .expect("transaction must compile");
    let outcome = engine
        .evaluate(&transaction, &EmptyLists)
        .expect("evaluation must succeed");

    assert_eq!(outcome.output("OUT"), Some("one"));
    assert_eq!(outcome.output("OTHER"), None);
    assert_eq!(outcome.output("RISK"), Some("100"));
    assert_eq!(
        outcome.fired,
        vec![Some("first".to_owned()), Some("second".to_owned())]
    );
    assert_eq!(outcome.traces[0].code, TraceCode::Fired);
    assert!(outcome.traces[0].actions_applied);
    assert_eq!(outcome.traces[0].score_contributions[0].points, 80);
    assert_eq!(outcome.traces[1].code, TraceCode::Fired);
    assert!(!outcome.traces[1].actions_applied);
}

#[test]
fn absence_is_reported_only_when_the_key_was_not_carried() {
    let mut condition = text(Operator::EqualsText, &["x"]);
    condition.matches_when_absent = true;
    let engine = Engine::new(
        rule_set(vec![rule("absent", vec![condition.clone()])]),
        Limits::default(),
    )
    .expect("rule must compile");

    let missing = engine
        .transaction(Vec::new())
        .expect("transaction must compile");
    let missing_outcome = engine
        .evaluate(&missing, &EmptyLists)
        .expect("evaluation must succeed");
    assert!(missing_outcome.unevaluable.contains("V"));

    let null = engine
        .transaction(vec![("V".to_owned(), None)])
        .expect("transaction must compile");
    let null_outcome = engine
        .evaluate(&null, &EmptyLists)
        .expect("evaluation must succeed");
    assert!(null_outcome.unevaluable.is_empty());
}

#[test]
fn invalid_candidate_and_runtime_overflow_fail_closed() {
    let invalid = Engine::new(
        rule_set(vec![rule(
            "bad",
            vec![text(Operator::EqualsText, &["a*\\d"])],
        )]),
        Limits::default(),
    );
    assert!(invalid.is_err());

    let mut first = rule("first", Vec::new());
    first.scores.push(Score {
        variable: "RISK".to_owned(),
        points: i64::MAX,
    });
    let mut second = rule("second", Vec::new());
    second.scores.push(Score {
        variable: "RISK".to_owned(),
        points: 1,
    });
    let engine = Engine::new(rule_set(vec![first, second]), Limits::default())
        .expect("overflow rules must compile");
    let transaction = engine
        .transaction(Vec::new())
        .expect("transaction must compile");
    assert_eq!(
        engine.evaluate(&transaction, &EmptyLists),
        Err(EvaluationError::ScoreOverflow {
            variable: "RISK".to_owned()
        })
    );
}

#[test]
fn missing_reference_list_fails_even_for_a_negative_operator() {
    let mut condition = compare(
        "V",
        Operator::NotElementOfList,
        ConditionValue::ListRef { list_id: 42 },
    );
    condition.matches_when_absent = true;
    let engine = Engine::new(
        rule_set(vec![rule("missing-list", vec![condition])]),
        Limits::default(),
    )
    .expect("list rule must compile");
    let transaction = engine
        .transaction(Vec::new())
        .expect("transaction must compile");

    assert_eq!(
        engine.evaluate(&transaction, &EmptyLists),
        Err(EvaluationError::MissingList { list_id: 42 })
    );
}

#[test]
fn trace_uses_stable_codes_and_condition_indexes() {
    let engine = Engine::new(
        rule_set(vec![rule(
            "trace",
            vec![
                text(Operator::EqualsText, &["match"]),
                compare(
                    "SECOND",
                    Operator::EqualsText,
                    ConditionValue::Text {
                        values: vec!["wanted".to_owned()],
                    },
                ),
            ],
        )]),
        Limits::default(),
    )
    .expect("trace rule must compile");
    let transaction = engine
        .transaction(vec![
            ("V".to_owned(), Some("match".to_owned())),
            ("SECOND".to_owned(), Some("different".to_owned())),
        ])
        .expect("transaction must compile");
    let outcome = engine
        .evaluate(&transaction, &EmptyLists)
        .expect("evaluation must succeed");

    assert_eq!(outcome.traces[0].code, TraceCode::ConditionNotMatched);
    assert_eq!(outcome.traces[0].failed_condition, Some(1));
    assert!(!outcome.traces[0].actions_applied);
    assert_eq!(outcome.traces[0].score_contributions, Vec::new());
}

#[test]
fn ambiguous_actions_and_inverted_ranges_are_rejected() {
    let mut repeated_action = rule("actions", Vec::new());
    repeated_action.actions.push(Action {
        variable: "out".to_owned(),
        value: Some("later".to_owned()),
    });
    assert!(Engine::new(rule_set(vec![repeated_action]), Limits::default()).is_err());

    let inverted = number(Operator::ElementOfNumber, "20", "10");
    assert!(
        Engine::new(
            rule_set(vec![rule("range", vec![inverted])]),
            Limits::default()
        )
        .is_err()
    );
}

#[test]
fn score_outputs_follow_first_contribution_order() {
    let mut scored = rule("scores", Vec::new());
    scored.scores = vec![
        Score {
            variable: "Z_SCORE".to_owned(),
            points: 1,
        },
        Score {
            variable: "A_SCORE".to_owned(),
            points: 2,
        },
        Score {
            variable: "z_score".to_owned(),
            points: 3,
        },
    ];
    let engine =
        Engine::new(rule_set(vec![scored]), Limits::default()).expect("score rules must compile");
    let transaction = engine
        .transaction(Vec::new())
        .expect("transaction must compile");
    let outcome = engine
        .evaluate(&transaction, &EmptyLists)
        .expect("evaluation must succeed");

    let variables: Vec<_> = outcome
        .outputs
        .iter()
        .map(|output| output.variable.as_str())
        .collect();
    assert_eq!(variables, vec!["OUT", "Z_SCORE", "A_SCORE"]);
    assert_eq!(outcome.output("Z_SCORE"), Some("4"));
}
