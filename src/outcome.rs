use std::collections::BTreeSet;
use std::fmt;

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Outcome {
    pub outputs: Vec<Output>,
    pub traces: Vec<RuleTrace>,
    pub fired: Vec<Option<String>>,
    pub unevaluable: BTreeSet<String>,
}

impl Outcome {
    #[must_use]
    pub fn output(&self, variable: &str) -> Option<&str> {
        let variable = variable.to_uppercase();
        self.outputs
            .iter()
            .find(|output| output.variable == variable)
            .and_then(|output| output.value.as_deref())
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Output {
    pub variable: String,
    pub value: Option<String>,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuleTrace {
    pub ordinal: usize,
    pub rule_number: Option<i32>,
    pub name: Option<String>,
    pub code: TraceCode,
    pub failed_condition: Option<usize>,
    pub actions_applied: bool,
    pub score_contributions: Vec<ScoreContribution>,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum TraceCode {
    Inactive,
    ConditionNotMatched,
    Fired,
    ShadowFired,
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScoreContribution {
    pub variable: String,
    pub points: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EvaluationError {
    TransactionExceedsEngineLimits,
    MissingList { list_id: u64 },
    ScoreOverflow { variable: String },
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TransactionExceedsEngineLimits => {
                formatter.write_str("transaction exceeds this engine's limits")
            }
            Self::MissingList { list_id } => {
                write!(formatter, "reference list {list_id} is missing")
            }
            Self::ScoreOverflow { variable } => {
                write!(formatter, "score accumulation overflowed for '{variable}'")
            }
        }
    }
}

impl std::error::Error for EvaluationError {}
