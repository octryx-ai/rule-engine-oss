//! Shared builders for the typed-input tests.

pub use std::collections::BTreeMap;

pub use canonical_rule_engine::{
    Action, CompositeMode, Condition, ConditionExpression, ConditionTerm, ConditionValue,
    EmptyLists, Engine, InputValue, Limits, Number, NumberRange, Operator, Outcome, Rule, RuleSet,
    SCHEMA_VERSION, Usage,
};

pub fn rule(name: &str, conditions: Vec<Condition>) -> Rule {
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

pub fn rule_set(rules: Vec<Rule>) -> RuleSet {
    RuleSet {
        schema_version: SCHEMA_VERSION,
        rules,
        score_bounds: BTreeMap::new(),
    }
}

pub fn compare(variable: &str, operator: Operator, value: ConditionValue) -> Condition {
    Condition {
        variable: variable.to_owned(),
        matches_when_absent: false,
        expression: ConditionExpression::Compare { operator, value },
    }
}

pub fn text(variable: &str, operator: Operator, values: &[&str]) -> Condition {
    compare(
        variable,
        operator,
        ConditionValue::Text {
            values: values.iter().map(|value| (*value).to_owned()).collect(),
        },
    )
}

pub fn number(variable: &str, operator: Operator, low: &str, high: &str) -> Condition {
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

pub fn engine(rules: Vec<Rule>) -> Engine {
    Engine::new(rule_set(rules), Limits::default()).expect("test rule must compile")
}

pub fn engine_with(rules: Vec<Rule>, limits: Limits) -> Engine {
    Engine::new(rule_set(rules), limits).expect("test rule must compile")
}

pub fn evaluate_text(engine: &Engine, entries: &[(&str, &str)]) -> Outcome {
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

pub fn evaluate_values(engine: &Engine, entries: Vec<(&str, InputValue)>) -> Outcome {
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

pub fn usage_of(engine: &Engine) -> BTreeMap<String, Usage> {
    engine
        .variables()
        .map(|(variable, usage)| (variable.to_owned(), usage))
        .collect()
}

/// A deterministic generator, so the property tests need no extra dependency.
pub struct SplitMix64(pub u64);

impl SplitMix64 {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut bits = self.0;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        bits ^ (bits >> 31)
    }

    /// An arbitrary `f64`, including `NaN`, infinities and subnormals.
    pub fn any_f64(&mut self) -> f64 {
        f64::from_bits(self.next())
    }

    /// A finite `f64` between roughly `2^-100` and `2^100`.
    pub fn moderate_f64(&mut self) -> f64 {
        let sign = self.next() & (1 << 63);
        let exponent = 923 + self.next() % 201;
        let mantissa = self.next() >> 12;
        f64::from_bits(sign | (exponent << 52) | mantissa)
    }

    pub fn any_i64(&mut self) -> i64 {
        i64::from_ne_bytes(self.next().to_ne_bytes())
    }
}
