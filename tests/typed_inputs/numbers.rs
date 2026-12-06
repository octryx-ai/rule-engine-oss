//! `Number`: notation, equality, conversions and the decimal envelope.

use super::support::*;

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
