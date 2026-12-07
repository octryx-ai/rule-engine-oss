//! `Engine::transaction_values`: decisions, refusals and limits.

use super::support::*;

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
