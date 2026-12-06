use std::collections::BTreeMap;

use canonical_rule_engine::{
    Action, CompositeMode, Condition, ConditionExpression, ConditionTerm, ConditionValue,
    EmptyLists, Engine, InputValue, Limits, Number, NumberRange, Operator, Outcome, Rule, RuleSet,
    SCHEMA_VERSION, Usage,
};

fn rule(name: &str, conditions: Vec<Condition>) -> Rule {
    Rule {
        name: Some(name.to_owned()),
        number: None,
        active: true,
        conditions,
        actions: vec![Action {
            variable: "OUT".to_owned(),
            value: Some("yes".to_owned()),
        }],
        scores: Vec::new(),
    }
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

fn text(variable: &str, operator: Operator, values: &[&str]) -> Condition {
    compare(
        variable,
        operator,
        ConditionValue::Text {
            values: values.iter().map(|value| (*value).to_owned()).collect(),
        },
    )
}

fn number(variable: &str, operator: Operator, low: &str, high: &str) -> Condition {
    compare(
        variable,
        operator,
        ConditionValue::Number {
            ranges: vec![NumberRange {
                low: Some(low.to_owned()),
                high: Some(high.to_owned()),
            }],
        },
    )
}

fn engine(rules: Vec<Rule>) -> Engine {
    Engine::new(rule_set(rules), Limits::default()).expect("test rule must compile")
}

fn engine_with(rules: Vec<Rule>, limits: Limits) -> Engine {
    Engine::new(rule_set(rules), limits).expect("test rule must compile")
}

fn evaluate_text(engine: &Engine, entries: &[(&str, &str)]) -> Outcome {
    let transaction = engine
        .transaction(
            entries
                .iter()
                .map(|(variable, value)| ((*variable).to_owned(), Some((*value).to_owned())))
                .collect(),
        )
        .expect("text transaction must be valid");
    engine
        .evaluate(&transaction, &EmptyLists)
        .expect("evaluation must succeed")
}

fn evaluate_values(engine: &Engine, entries: Vec<(&str, InputValue)>) -> Outcome {
    let transaction = engine
        .transaction_values(
            entries
                .into_iter()
                .map(|(variable, value)| (variable.to_owned(), Some(value)))
                .collect(),
        )
        .expect("typed transaction must be valid");
    engine
        .evaluate(&transaction, &EmptyLists)
        .expect("evaluation must succeed")
}

fn usage_of(engine: &Engine) -> BTreeMap<String, Usage> {
    engine
        .variables()
        .map(|(variable, usage)| (variable.to_owned(), usage))
        .collect()
}

/// A deterministic generator, so the property tests need no extra dependency.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut bits = self.0;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        bits ^ (bits >> 31)
    }

    /// An arbitrary `f64`, including `NaN`, infinities and subnormals.
    fn any_f64(&mut self) -> f64 {
        f64::from_bits(self.next())
    }

    /// A finite `f64` between roughly `2^-100` and `2^100`.
    fn moderate_f64(&mut self) -> f64 {
        let sign = self.next() & (1 << 63);
        let exponent = 923 + self.next() % 201;
        let mantissa = self.next() >> 12;
        f64::from_bits(sign | (exponent << 52) | mantissa)
    }

    fn any_i64(&mut self) -> i64 {
        i64::from_ne_bytes(self.next().to_ne_bytes())
    }
}

#[test]
fn numbers_write_the_canonical_plain_notation() {
    let plain = |input: &str| {
        Number::parse(input)
            .expect("test decimal must parse")
            .to_plain_string()
    };
    assert_eq!(plain("-0"), "0");
    assert_eq!(plain("001.2300"), "1.23");
    assert_eq!(plain("1e-3"), "0.001");
    assert_eq!(plain("2E+2"), "200");
    assert_eq!(Number::from_i64(-1200).to_plain_string(), "-1200");
    assert_eq!(
        Number::from_f64(0.1)
            .expect("0.1 must convert")
            .to_plain_string(),
        "0.1"
    );
    assert_eq!(
        Number::from_f64(-0.0)
            .expect("-0.0 must convert")
            .to_plain_string(),
        "0"
    );
}

#[test]
fn equal_values_compare_equal_whatever_their_source_text() {
    assert_eq!(
        Number::from_i64(100),
        Number::parse("1e2").expect("must parse")
    );
    assert_eq!(
        Number::from_f64(1.5).expect("1.5 must convert"),
        Number::parse("15e-1").expect("must parse")
    );
    assert_eq!(
        Number::parse("1.0").expect("must parse"),
        Number::parse("1.00").expect("must parse")
    );
    assert_ne!(Number::from_i64(1), Number::from_i64(2));
}

#[test]
fn from_f64_equals_parsing_the_shortest_round_trip_text() {
    let mut generator = SplitMix64(0x5EED_1234_ABCD_0001);
    for _ in 0..20_000 {
        let value = generator.any_f64();
        assert_eq!(
            Number::from_f64(value),
            Number::parse(&format!("{value:?}")),
            "arbitrary f64 {value:?}"
        );
    }
    for _ in 0..20_000 {
        let value = generator.moderate_f64();
        let number = Number::from_f64(value).expect("moderate f64 must convert");
        assert_eq!(
            Ok(number.clone()),
            Number::parse(&format!("{value:?}")),
            "moderate f64 {value:?}"
        );
        assert_eq!(
            Number::parse(&number.to_plain_string()),
            Ok(number),
            "canonical text of {value:?}"
        );
    }
}

#[test]
fn from_i64_equals_parsing_the_decimal_text() {
    let mut generator = SplitMix64(0x5EED_1234_ABCD_0002);
    for _ in 0..20_000 {
        let value = generator.any_i64();
        assert_eq!(
            Number::parse(&value.to_string()),
            Ok(Number::from_i64(value)),
            "i64 {value}"
        );
    }
    for value in [0, 1, -1, 10, -100, i64::MIN, i64::MAX] {
        assert_eq!(
            Number::parse(&value.to_string()),
            Ok(Number::from_i64(value)),
            "i64 {value}"
        );
    }
}

#[test]
fn from_f64_refuses_nan_infinity_and_values_outside_the_envelope() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(
            Number::from_f64(value).is_err(),
            "{value:?} must not convert"
        );
    }
    assert!(Number::from_f64(f64::MAX).is_err());
    assert!(Number::from_f64(f64::MIN_POSITIVE).is_err());
    assert!(Number::from_f64(1e300).is_err());
    assert!(Number::from_f64(-1e-300).is_err());
    assert!(Number::from_f64(1e100).is_ok());
    assert!(Number::from_f64(-1e-100).is_ok());
}

#[test]
fn parse_keeps_the_v1_decimal_envelope() {
    let maxima = Limits::default();
    let digits = "1".repeat(maxima.max_decimal_digits);
    assert!(Number::parse(&digits).is_ok());
    assert!(Number::parse(&format!("{digits}1")).is_err());

    let exponent = maxima.max_decimal_exponent;
    assert!(Number::parse(&format!("1e{exponent}")).is_ok());
    assert!(Number::parse(&format!("1e-{}", exponent + 1)).is_err());
    assert!(Number::parse(&format!("1e{}", exponent + 1)).is_err());

    for malformed in ["", " ", "abc", "1.2.3", "1e", "e5", "--1", "0x10"] {
        let error = Number::parse(malformed).expect_err("malformed text must be refused");
        assert_ne!(error.message(), "");
    }
}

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

#[test]
fn a_number_decides_like_its_text_for_a_number_only_variable() {
    let engine = engine(vec![rule(
        "amount",
        vec![number("AMOUNT", Operator::GreaterThanNumber, "100", "100")],
    )]);
    let expected = evaluate_text(&engine, &[("amount", "200.0")]);
    assert_eq!(expected.fired, vec![Some("amount".to_owned())]);

    let typed = evaluate_values(
        &engine,
        vec![(
            "amount",
            InputValue::Number(Number::parse("200.0").expect("must parse")),
        )],
    );
    assert_eq!(typed, expected);

    let unparsable = evaluate_values(
        &engine,
        vec![("amount", InputValue::Number(Number::from_i64(50)))],
    );
    assert_eq!(unparsable.fired, Vec::new());
}

#[test]
fn a_number_is_refused_for_a_variable_read_as_text() {
    let merchant = engine(vec![rule(
        "merchant",
        vec![text("MERCHANT", Operator::EqualsText, &["ACME"])],
    )]);
    let refused = merchant.transaction_values(vec![(
        "merchant".to_owned(),
        Some(InputValue::Number(Number::from_i64(42))),
    )]);
    let error = refused.expect_err("a number for a text variable must be refused");
    assert!(error.message().contains("reads it as text"));

    let blank = engine(vec![rule(
        "empty",
        vec![compare("V", Operator::IsEmptyText, ConditionValue::None)],
    )]);
    assert!(
        blank
            .transaction_values(vec![(
                "V".to_owned(),
                Some(InputValue::Number(Number::from_i64(1)))
            )])
            .is_err()
    );
}

#[test]
fn both_carries_the_host_text_and_the_host_number() {
    let engine = engine(vec![rule(
        "mixed",
        vec![
            text("V", Operator::EqualsText, &["200.0"]),
            number("V", Operator::GreaterThanNumber, "100", "100"),
        ],
    )]);
    let expected = evaluate_text(&engine, &[("V", "200.0")]);
    assert_eq!(expected.fired, vec![Some("mixed".to_owned())]);

    let typed = evaluate_values(
        &engine,
        vec![(
            "V",
            InputValue::Both {
                text: "200.0".to_owned(),
                number: Number::parse("200.0").expect("must parse"),
            },
        )],
    );
    assert_eq!(typed, expected);

    // The engine parses nothing: a text that is no decimal still decides as
    // the number the host supplied.
    let supplied = evaluate_values(
        &engine,
        vec![(
            "V",
            InputValue::Both {
                text: "not a decimal".to_owned(),
                number: Number::from_i64(200),
            },
        )],
    );
    assert_eq!(supplied.fired, Vec::new());
}

#[test]
fn both_never_parses_the_host_text_for_a_number_only_variable() {
    let engine = engine(vec![rule(
        "amount",
        vec![number("AMOUNT", Operator::GreaterThanNumber, "100", "100")],
    )]);
    let text_only = evaluate_text(&engine, &[("amount", "not a decimal")]);
    assert_eq!(text_only.fired, Vec::new());

    let supplied = evaluate_values(
        &engine,
        vec![(
            "amount",
            InputValue::Both {
                text: "not a decimal".to_owned(),
                number: Number::from_i64(200),
            },
        )],
    );
    assert_eq!(supplied.fired, vec![Some("amount".to_owned())]);
}

#[test]
fn byte_limits_count_the_canonical_notation_of_a_number() {
    let limits = Limits {
        max_value_bytes: 8,
        ..Limits::default()
    };
    let engine = engine_with(
        vec![rule(
            "amount",
            vec![number("AMOUNT", Operator::GreaterThanNumber, "1", "1")],
        )],
        limits,
    );

    let long = Number::parse("123456789").expect("must parse");
    assert!(
        engine
            .transaction_values(vec![("amount".to_owned(), Some(InputValue::Number(long)))])
            .is_err()
    );
    assert!(
        engine
            .transaction(vec![("amount".to_owned(), Some("123456789".to_owned()))])
            .is_err()
    );

    let short = Number::parse("1e2").expect("must parse");
    assert_eq!(short.to_plain_string(), "100");
    assert!(
        engine
            .transaction_values(vec![("amount".to_owned(), Some(InputValue::Number(short)))])
            .is_ok()
    );
}

#[test]
fn decimal_limits_bound_a_number_like_its_source_text() {
    let digits = Limits {
        max_decimal_digits: 4,
        ..Limits::default()
    };
    let engine = engine_with(
        vec![rule(
            "amount",
            vec![number("AMOUNT", Operator::GreaterThanNumber, "1", "1")],
        )],
        digits,
    );
    let too_many = Number::parse("12345").expect("must parse");
    assert!(
        engine
            .transaction_values(vec![(
                "amount".to_owned(),
                Some(InputValue::Number(too_many))
            )])
            .is_err()
    );
    assert!(
        engine
            .transaction_values(vec![(
                "amount".to_owned(),
                Some(InputValue::Number(Number::from_i64(12_345)))
            )])
            .is_err()
    );
    assert!(
        engine
            .transaction_values(vec![(
                "amount".to_owned(),
                Some(InputValue::Number(Number::from_i64(1_234)))
            )])
            .is_ok()
    );

    // The text path is unchanged: the value stays, its number is unavailable.
    let outcome = evaluate_text(&engine, &[("amount", "12345")]);
    assert_eq!(outcome.fired, Vec::new());

    let exponent = Limits {
        max_decimal_exponent: 2,
        ..Limits::default()
    };
    let engine = engine_with(
        vec![rule(
            "amount",
            vec![number("AMOUNT", Operator::GreaterThanNumber, "1", "1")],
        )],
        exponent,
    );
    assert!(
        engine
            .transaction_values(vec![(
                "amount".to_owned(),
                Some(InputValue::Number(
                    Number::parse("1e3").expect("must parse")
                ))
            )])
            .is_err()
    );
    assert!(
        engine
            .transaction_values(vec![(
                "amount".to_owned(),
                Some(InputValue::Number(
                    Number::parse("1e2").expect("must parse")
                ))
            )])
            .is_ok()
    );
}

#[test]
fn typed_entries_keep_the_transaction_bounds_and_nulls() {
    let limits = Limits {
        max_transaction_values: 1,
        ..Limits::default()
    };
    let bounded = engine_with(
        vec![rule(
            "amount",
            vec![number("AMOUNT", Operator::GreaterThanNumber, "1", "1")],
        )],
        limits,
    );

    let amount_entry = || {
        (
            "amount".to_owned(),
            Some(InputValue::Number(Number::from_i64(2))),
        )
    };
    assert!(
        bounded
            .transaction_values(vec![amount_entry(), ("other".to_owned(), None)])
            .is_err()
    );
    assert!(
        bounded
            .transaction_values(vec![
                amount_entry(),
                ("AMOUNT".to_owned(), Some(InputValue::Text("3".to_owned()))),
            ])
            .is_err()
    );
    assert!(bounded.transaction_values(vec![amount_entry()]).is_ok());

    // A carried null stays distinguishable from a name that was not carried.
    let optional = engine(vec![rule(
        "optional",
        vec![number("OPTIONAL", Operator::GreaterThanNumber, "1", "1")],
    )]);
    let transaction = optional
        .transaction_values(vec![("optional".to_owned(), None)])
        .expect("carried null must be valid");
    let outcome = optional
        .evaluate(&transaction, &EmptyLists)
        .expect("evaluation must succeed");
    assert!(outcome.unevaluable.is_empty());
    assert_eq!(outcome.fired, Vec::new());
}
