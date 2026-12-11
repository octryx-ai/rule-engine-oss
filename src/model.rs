use std::collections::BTreeMap;

use crate::input::Usage;

pub const SCHEMA_VERSION: u16 = 1;

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RuleSet {
    pub schema_version: u16,
    pub rules: Vec<Rule>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub score_bounds: BTreeMap<String, ScoreBounds>,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Rule {
    pub name: Option<String>,
    pub number: Option<i32>,
    pub active: bool,
    #[cfg_attr(feature = "serde", serde(default))]
    pub shadow_only: bool,
    pub conditions: Vec<Condition>,
    pub actions: Vec<Action>,
    pub scores: Vec<Score>,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Condition {
    pub variable: String,
    pub matches_when_absent: bool,
    pub expression: ConditionExpression,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(
    feature = "serde",
    serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)
)]
pub enum ConditionExpression {
    Compare {
        operator: Operator,
        value: ConditionValue,
    },
    Composite {
        mode: CompositeMode,
        terms: Vec<ConditionTerm>,
    },
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ConditionTerm {
    pub operator: Operator,
    pub value: ConditionValue,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum CompositeMode {
    All,
    Any,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(
    feature = "serde",
    serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)
)]
pub enum ConditionValue {
    None,
    Text { values: Vec<String> },
    Number { ranges: Vec<NumberRange> },
    Entries { values: Vec<String> },
    ListRef { list_id: u64 },
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct NumberRange {
    pub low: Option<String>,
    pub high: Option<String>,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Action {
    pub variable: String,
    /// The technical value written by the rule, not its display label.
    pub value: Option<String>,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Score {
    pub variable: String,
    pub points: i64,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ScoreBounds {
    pub min: Option<i64>,
    pub max: Option<i64>,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Limits {
    pub max_rules: usize,
    pub max_conditions_per_rule: usize,
    pub max_actions_per_rule: usize,
    pub max_scores_per_rule: usize,
    pub max_composite_terms: usize,
    pub max_values_per_condition: usize,
    pub max_transaction_values: usize,
    pub max_variable_bytes: usize,
    pub max_name_bytes: usize,
    pub max_value_bytes: usize,
    pub max_total_rule_bytes: usize,
    pub max_decimal_digits: usize,
    pub max_decimal_exponent: i32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_rules: 4_096,
            max_conditions_per_rule: 256,
            max_actions_per_rule: 64,
            max_scores_per_rule: 64,
            max_composite_terms: 64,
            max_values_per_condition: 256,
            max_transaction_values: 4_096,
            max_variable_bytes: 128,
            max_name_bytes: 512,
            max_value_bytes: 4_096,
            max_total_rule_bytes: 32 * 1024 * 1024,
            max_decimal_digits: 128,
            max_decimal_exponent: 128,
        }
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operator {
    #[cfg_attr(feature = "serde", serde(rename = "EQUALS_TEXT"))]
    EqualsText,
    #[cfg_attr(feature = "serde", serde(rename = "NOT_EQUALS_TEXT"))]
    NotEqualsText,
    #[cfg_attr(feature = "serde", serde(rename = "CONTAINS_TEXT"))]
    ContainsText,
    #[cfg_attr(feature = "serde", serde(rename = "NOT_CONTAINS_TEXT"))]
    NotContainsText,
    #[cfg_attr(feature = "serde", serde(rename = "STARTS_WITH_TEXT"))]
    StartsWithText,
    #[cfg_attr(feature = "serde", serde(rename = "NOT_STARTS_WITH_TEXT"))]
    NotStartsWithText,
    #[cfg_attr(feature = "serde", serde(rename = "ENDS_WITH_TEXT"))]
    EndsWithText,
    #[cfg_attr(feature = "serde", serde(rename = "NOT_ENDS_WITH_TEXT"))]
    NotEndsWithText,
    #[cfg_attr(feature = "serde", serde(rename = "IS_EMPTY_TEXT"))]
    IsEmptyText,
    #[cfg_attr(feature = "serde", serde(rename = "IS_NOT_EMPTY_TEXT"))]
    IsNotEmptyText,
    #[cfg_attr(feature = "serde", serde(rename = "EQUALS_NUMBER"))]
    EqualsNumber,
    #[cfg_attr(feature = "serde", serde(rename = "NOT_EQUALS_NUMBER"))]
    NotEqualsNumber,
    #[cfg_attr(feature = "serde", serde(rename = "LT_NUMBER"))]
    LessThanNumber,
    #[cfg_attr(feature = "serde", serde(rename = "LTEQ_NUMBER"))]
    LessThanOrEqualNumber,
    #[cfg_attr(feature = "serde", serde(rename = "GT_NUMBER"))]
    GreaterThanNumber,
    #[cfg_attr(feature = "serde", serde(rename = "GTEQ_NUMBER"))]
    GreaterThanOrEqualNumber,
    #[cfg_attr(feature = "serde", serde(rename = "ELEMENT_OF_NUMBER"))]
    ElementOfNumber,
    #[cfg_attr(feature = "serde", serde(rename = "NOT_ELEMENT_OF_NUMBER"))]
    NotElementOfNumber,
    #[cfg_attr(feature = "serde", serde(rename = "ELEMENT_OF_LIST"))]
    ElementOfList,
    #[cfg_attr(feature = "serde", serde(rename = "NOT_ELEMENT_OF_LIST"))]
    NotElementOfList,
    #[cfg_attr(feature = "serde", serde(rename = "IS_EMPTY_LIST"))]
    IsEmptyList,
    #[cfg_attr(feature = "serde", serde(rename = "EQUALS_OPTION"))]
    EqualsOption,
}

impl Operator {
    /// Reports how this operator reads the value of its variable.
    ///
    /// This classification must stay in step with `evaluate::apply`, which
    /// reads text or number for exactly these operators.
    pub(crate) const fn usage(self) -> Usage {
        match self {
            Self::EqualsNumber
            | Self::NotEqualsNumber
            | Self::LessThanNumber
            | Self::LessThanOrEqualNumber
            | Self::GreaterThanNumber
            | Self::GreaterThanOrEqualNumber
            | Self::ElementOfNumber
            | Self::NotElementOfNumber => Usage {
                text: false,
                number: true,
            },
            Self::EqualsText
            | Self::NotEqualsText
            | Self::ContainsText
            | Self::NotContainsText
            | Self::StartsWithText
            | Self::NotStartsWithText
            | Self::EndsWithText
            | Self::NotEndsWithText
            | Self::IsEmptyText
            | Self::IsNotEmptyText
            | Self::ElementOfList
            | Self::NotElementOfList
            | Self::IsEmptyList
            | Self::EqualsOption => Usage {
                text: true,
                number: false,
            },
        }
    }
}
