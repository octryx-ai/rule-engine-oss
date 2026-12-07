//! `Engine::variables`: how active rules read each variable.

use super::support::*;

#[test]
fn variables_report_how_active_rules_read_each_variable() {
    let mut inactive = rule(
        "inactive",
        vec![text("SKIPPED", Operator::EqualsText, &["x"])],
    );
    inactive.active = false;
    let rules = vec![
        rule(
            "reads",
            vec![
                text("text_only", Operator::EqualsText, &["x"]),
                number("number_only", Operator::GreaterThanNumber, "1", "1"),
                compare("both", Operator::IsEmptyText, ConditionValue::None),
                compare(
                    "both",
                    Operator::LessThanNumber,
                    ConditionValue::Number {
                        ranges: vec![NumberRange {
                            low: Some("1".to_owned()),
                            high: Some("1".to_owned()),
                        }],
                    },
                ),
                Condition {
                    variable: "composite".to_owned(),
                    matches_when_absent: false,
                    expression: ConditionExpression::Composite {
                        mode: CompositeMode::Any,
                        terms: vec![
                            ConditionTerm {
                                operator: Operator::ContainsText,
                                value: ConditionValue::Text {
                                    values: vec!["x".to_owned()],
                                },
                            },
                            ConditionTerm {
                                operator: Operator::ElementOfNumber,
                                value: ConditionValue::Number {
                                    ranges: vec![NumberRange {
                                        low: Some("1".to_owned()),
                                        high: Some("2".to_owned()),
                                    }],
                                },
                            },
                        ],
                    },
                },
            ],
        ),
        inactive,
    ];
    let engine = engine(rules);

    let expected = BTreeMap::from([
        (
            "BOTH".to_owned(),
            Usage {
                text: true,
                number: true,
            },
        ),
        (
            "COMPOSITE".to_owned(),
            Usage {
                text: true,
                number: true,
            },
        ),
        (
            "NUMBER_ONLY".to_owned(),
            Usage {
                text: false,
                number: true,
            },
        ),
        (
            "TEXT_ONLY".to_owned(),
            Usage {
                text: true,
                number: false,
            },
        ),
    ]);
    assert_eq!(usage_of(&engine), expected);
    assert_eq!(
        engine
            .variables()
            .map(|(variable, _)| variable)
            .collect::<Vec<_>>(),
        vec!["BOTH", "COMPOSITE", "NUMBER_ONLY", "TEXT_ONLY"]
    );
}

#[test]
fn every_operator_is_classified_as_text_or_number() {
    let text_operators = [
        Operator::EqualsText,
        Operator::NotEqualsText,
        Operator::ContainsText,
        Operator::NotContainsText,
        Operator::StartsWithText,
        Operator::NotStartsWithText,
        Operator::EndsWithText,
        Operator::NotEndsWithText,
        Operator::IsEmptyText,
        Operator::IsNotEmptyText,
        Operator::ElementOfList,
        Operator::NotElementOfList,
        Operator::IsEmptyList,
        Operator::EqualsOption,
    ];
    let number_operators = [
        Operator::EqualsNumber,
        Operator::NotEqualsNumber,
        Operator::LessThanNumber,
        Operator::LessThanOrEqualNumber,
        Operator::GreaterThanNumber,
        Operator::GreaterThanOrEqualNumber,
        Operator::ElementOfNumber,
        Operator::NotElementOfNumber,
    ];

    for operator in text_operators {
        let value = if matches!(
            operator,
            Operator::IsEmptyText | Operator::IsNotEmptyText | Operator::IsEmptyList
        ) {
            ConditionValue::None
        } else if matches!(
            operator,
            Operator::ElementOfList | Operator::NotElementOfList | Operator::EqualsOption
        ) {
            ConditionValue::Entries {
                values: vec!["x".to_owned()],
            }
        } else {
            ConditionValue::Text {
                values: vec!["x".to_owned()],
            }
        };
        let engine = engine(vec![rule("reads", vec![compare("V", operator, value)])]);
        assert_eq!(
            usage_of(&engine).get("V").copied(),
            Some(Usage {
                text: true,
                number: false
            }),
            "{operator:?}"
        );
    }

    for operator in number_operators {
        let engine = engine(vec![rule(
            "reads",
            vec![compare(
                "V",
                operator,
                ConditionValue::Number {
                    ranges: vec![NumberRange {
                        low: Some("1".to_owned()),
                        high: Some("1".to_owned()),
                    }],
                },
            )],
        )]);
        assert_eq!(
            usage_of(&engine).get("V").copied(),
            Some(Usage {
                text: false,
                number: true
            }),
            "{operator:?}"
        );
    }
}
