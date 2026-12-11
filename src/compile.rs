use std::collections::{BTreeMap, BTreeSet};

use crate::compiled::{
    CompiledAction, CompiledCondition, CompiledExpression, CompiledRange, CompiledRule,
    CompiledScore, CompiledTerm, CompiledValue, referenced_lists, variable_usage,
};
use crate::decimal::Decimal;
use crate::errors::{BuildError, BuildErrorKind};
use crate::input::{InputValue, Usage};
use crate::limits::validate_limits;
use crate::model::{
    Condition, ConditionExpression, ConditionTerm, ConditionValue, Limits, NumberRange, Operator,
    Rule, RuleSet, SCHEMA_VERSION, ScoreBounds,
};
use crate::transaction::{Transaction, TransactionError};
use crate::wildcard::TextMatcher;

#[derive(Clone, Debug)]
pub struct Engine {
    pub(crate) rules: Vec<CompiledRule>,
    pub(crate) score_bounds: BTreeMap<String, ScoreBounds>,
    pub(crate) referenced_lists: BTreeSet<u64>,
    pub(crate) usage: BTreeMap<String, Usage>,
    pub(crate) limits: Limits,
}

impl Engine {
    /// Validates and compiles one immutable rule set.
    ///
    /// # Errors
    ///
    /// Returns [`BuildError`] when the schema version is unsupported, a bound
    /// is exceeded, or a rule contains an invalid typed value, decimal, or
    /// wildcard.
    pub fn new(rule_set: RuleSet, limits: Limits) -> Result<Self, BuildError> {
        validate_limits(&limits)?;
        if rule_set.schema_version != SCHEMA_VERSION {
            return Err(BuildError::new(
                BuildErrorKind::UnsupportedVersion,
                "schema_version",
                format!(
                    "schema version {} is unsupported; expected {SCHEMA_VERSION}",
                    rule_set.schema_version
                ),
            ));
        }
        if rule_set.rules.len() > limits.max_rules {
            return Err(bound("rules", rule_set.rules.len(), limits.max_rules));
        }

        let mut budget = Budget::default();
        let mut rules = Vec::with_capacity(rule_set.rules.len());
        for (index, rule) in rule_set.rules.into_iter().enumerate() {
            rules.push(compile_rule(
                rule,
                &limits,
                &mut budget,
                &format!("rules[{index}]"),
            )?);
        }

        let mut score_bounds = BTreeMap::new();
        if rule_set.score_bounds.len() > limits.max_rules {
            return Err(bound(
                "score_bounds",
                rule_set.score_bounds.len(),
                limits.max_rules,
            ));
        }
        for (source_variable, bounds) in rule_set.score_bounds {
            let path = format!("score_bounds.{source_variable}");
            let variable = variable(&source_variable, &limits, &mut budget, &path)?;
            if bounds
                .min
                .zip(bounds.max)
                .is_some_and(|(min, max)| min > max)
            {
                return Err(BuildError::invalid(
                    path,
                    "score minimum is greater than its maximum",
                ));
            }
            if score_bounds.insert(variable.clone(), bounds).is_some() {
                return Err(BuildError::invalid(
                    path,
                    format!("score bounds repeat '{variable}' after case normalization"),
                ));
            }
        }

        let referenced_lists = referenced_lists(&rules);
        let usage = variable_usage(&rules);
        Ok(Self {
            rules,
            score_bounds,
            referenced_lists,
            usage,
            limits,
        })
    }

    /// Creates a transaction under the exact limits compiled into this engine.
    ///
    /// # Errors
    ///
    /// Returns [`TransactionError`] for duplicate normalized variables or any
    /// transaction field or aggregate that exceeds the configured limits.
    pub fn transaction(
        &self,
        entries: Vec<(String, Option<String>)>,
    ) -> Result<Transaction, TransactionError> {
        Transaction::new(entries, &self.limits)
    }

    /// Creates a transaction from typed values under this engine's limits.
    ///
    /// [`InputValue::Text`] behaves exactly like [`Engine::transaction`];
    /// [`InputValue::Number`] and [`InputValue::Both`] supply the number
    /// directly and are never parsed. Byte limits count the canonical plain
    /// notation of a number, the decimal limits its source digits and exponent.
    ///
    /// A pure [`InputValue::Number`] is refused for a variable that an active
    /// rule reads as text; for identical decisions a host passes `Number` only
    /// where [`Usage::text`] is `false`, and `Text` or `Both` otherwise.
    ///
    /// # Errors
    ///
    /// Returns [`TransactionError`] for duplicate normalized variables, a value
    /// that exceeds a limit, or a pure number for a variable read as text.
    pub fn transaction_values(
        &self,
        entries: Vec<(String, Option<InputValue>)>,
    ) -> Result<Transaction, TransactionError> {
        Transaction::from_values(entries, &self.limits, &self.usage)
    }

    /// Reports how the conditions of the active rules read each variable: once
    /// per normalized name, in ascending order, inactive rules excluded.
    pub fn variables(&self) -> impl Iterator<Item = (&str, Usage)> {
        self.usage
            .iter()
            .map(|(variable, usage)| (variable.as_str(), *usage))
    }

    #[must_use]
    pub const fn limits(&self) -> &Limits {
        &self.limits
    }
}

fn compile_rule(
    rule: Rule,
    limits: &Limits,
    budget: &mut Budget,
    path: &str,
) -> Result<CompiledRule, BuildError> {
    count(
        &format!("{path}.conditions"),
        rule.conditions.len(),
        limits.max_conditions_per_rule,
    )?;
    count(
        &format!("{path}.actions"),
        rule.actions.len(),
        limits.max_actions_per_rule,
    )?;
    count(
        &format!("{path}.scores"),
        rule.scores.len(),
        limits.max_scores_per_rule,
    )?;
    if let Some(name) = &rule.name {
        if name.len() > limits.max_name_bytes {
            return Err(bound(
                &format!("{path}.name"),
                name.len(),
                limits.max_name_bytes,
            ));
        }
        budget.add(name.len(), limits, &format!("{path}.name"))?;
    }

    let mut conditions = Vec::with_capacity(rule.conditions.len());
    for (index, condition) in rule.conditions.into_iter().enumerate() {
        conditions.push(compile_condition(
            condition,
            limits,
            budget,
            &format!("{path}.conditions[{index}]"),
        )?);
    }

    let mut actions = Vec::with_capacity(rule.actions.len());
    let mut action_targets = BTreeSet::new();
    for (index, action) in rule.actions.into_iter().enumerate() {
        let action_path = format!("{path}.actions[{index}]");
        let variable = variable(&action.variable, limits, budget, &action_path)?;
        if !action_targets.insert(variable.clone()) {
            return Err(BuildError::invalid(
                action_path,
                format!("action target '{variable}' is repeated after case normalization"),
            ));
        }
        if let Some(value) = &action.value {
            value_bytes(value, limits, budget, &format!("{action_path}.value"))?;
        }
        actions.push(CompiledAction {
            variable,
            value: action.value,
        });
    }

    let mut scores = Vec::with_capacity(rule.scores.len());
    for (index, score) in rule.scores.into_iter().enumerate() {
        let score_path = format!("{path}.scores[{index}]");
        scores.push(CompiledScore {
            variable: variable(&score.variable, limits, budget, &score_path)?,
            points: score.points,
        });
    }

    Ok(CompiledRule {
        name: rule.name,
        number: rule.number,
        active: rule.active,
        shadow_only: rule.shadow_only,
        conditions,
        actions,
        scores,
    })
}

fn compile_condition(
    condition: Condition,
    limits: &Limits,
    budget: &mut Budget,
    path: &str,
) -> Result<CompiledCondition, BuildError> {
    let variable = variable(&condition.variable, limits, budget, path)?;
    let expression = match condition.expression {
        ConditionExpression::Compare { operator, value } => CompiledExpression::Compare {
            operator,
            value: compile_value(operator, value, limits, budget, &format!("{path}.value"))?,
        },
        ConditionExpression::Composite { mode, terms } => {
            count(
                &format!("{path}.terms"),
                terms.len(),
                limits.max_composite_terms,
            )?;
            if terms.is_empty() {
                return Err(BuildError::invalid(
                    path,
                    "composite condition has no terms",
                ));
            }
            let mut compiled = Vec::with_capacity(terms.len());
            for (index, term) in terms.into_iter().enumerate() {
                compiled.push(compile_term(
                    term,
                    limits,
                    budget,
                    &format!("{path}.terms[{index}]"),
                )?);
            }
            CompiledExpression::Composite {
                mode,
                terms: compiled,
            }
        }
    };
    Ok(CompiledCondition {
        variable,
        matches_when_absent: condition.matches_when_absent,
        expression,
    })
}

fn compile_term(
    term: ConditionTerm,
    limits: &Limits,
    budget: &mut Budget,
    path: &str,
) -> Result<CompiledTerm, BuildError> {
    Ok(CompiledTerm {
        operator: term.operator,
        value: compile_value(term.operator, term.value, limits, budget, path)?,
    })
}

fn compile_value(
    operator: Operator,
    value: ConditionValue,
    limits: &Limits,
    budget: &mut Budget,
    path: &str,
) -> Result<CompiledValue, BuildError> {
    match (operator, value) {
        (
            Operator::IsEmptyText | Operator::IsNotEmptyText | Operator::IsEmptyList,
            ConditionValue::None,
        ) => Ok(CompiledValue::None),
        (
            Operator::EqualsText
            | Operator::NotEqualsText
            | Operator::ContainsText
            | Operator::NotContainsText
            | Operator::StartsWithText
            | Operator::NotStartsWithText
            | Operator::EndsWithText
            | Operator::NotEndsWithText,
            ConditionValue::Text { values },
        ) => compile_text(values, limits, budget, path),
        (
            Operator::EqualsNumber
            | Operator::NotEqualsNumber
            | Operator::LessThanNumber
            | Operator::LessThanOrEqualNumber
            | Operator::GreaterThanNumber
            | Operator::GreaterThanOrEqualNumber
            | Operator::ElementOfNumber
            | Operator::NotElementOfNumber,
            ConditionValue::Number { ranges },
        ) => compile_ranges(ranges, limits, budget, path),
        (
            Operator::ElementOfList | Operator::NotElementOfList | Operator::EqualsOption,
            ConditionValue::Entries { values },
        ) => compile_entries(values, limits, budget, path),
        (
            Operator::ElementOfList
            | Operator::NotElementOfList
            | Operator::EqualsOption
            | Operator::EqualsText
            | Operator::NotEqualsText,
            ConditionValue::ListRef { list_id },
        ) => Ok(CompiledValue::ListRef(list_id)),
        _ => Err(BuildError::invalid(
            path,
            format!("operator {operator:?} is incompatible with this value kind"),
        )),
    }
}

fn compile_text(
    values: Vec<String>,
    limits: &Limits,
    budget: &mut Budget,
    path: &str,
) -> Result<CompiledValue, BuildError> {
    non_empty_values(&values, limits, path)?;
    let mut compiled = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let value_path = format!("{path}[{index}]");
        value_bytes(&value, limits, budget, &value_path)?;
        compiled.push(
            TextMatcher::compile(&value, limits.max_value_bytes).map_err(|message| {
                BuildError::new(BuildErrorKind::InvalidWildcard, value_path, message)
            })?,
        );
    }
    Ok(CompiledValue::Text(compiled))
}

fn compile_entries(
    values: Vec<String>,
    limits: &Limits,
    budget: &mut Budget,
    path: &str,
) -> Result<CompiledValue, BuildError> {
    non_empty_values(&values, limits, path)?;
    for (index, value) in values.iter().enumerate() {
        value_bytes(value, limits, budget, &format!("{path}[{index}]"))?;
    }
    Ok(CompiledValue::Entries(values))
}

fn compile_ranges(
    ranges: Vec<NumberRange>,
    limits: &Limits,
    budget: &mut Budget,
    path: &str,
) -> Result<CompiledValue, BuildError> {
    if ranges.is_empty() {
        return Err(BuildError::invalid(path, "number condition has no ranges"));
    }
    count(path, ranges.len(), limits.max_values_per_condition)?;
    let mut compiled = Vec::with_capacity(ranges.len());
    for (index, range) in ranges.into_iter().enumerate() {
        let range_path = format!("{path}[{index}]");
        let low = compile_decimal(range.low, limits, budget, &format!("{range_path}.low"))?;
        let high = compile_decimal(range.high, limits, budget, &format!("{range_path}.high"))?;
        if low.is_none() && high.is_none() {
            return Err(BuildError::invalid(range_path, "number range has no bound"));
        }
        if low
            .as_ref()
            .zip(high.as_ref())
            .is_some_and(|(low, high)| low > high)
        {
            return Err(BuildError::invalid(
                range_path,
                "number range low bound is greater than its high bound",
            ));
        }
        compiled.push(CompiledRange { low, high });
    }
    Ok(CompiledValue::Number(compiled))
}

fn compile_decimal(
    value: Option<String>,
    limits: &Limits,
    budget: &mut Budget,
    path: &str,
) -> Result<Option<Decimal>, BuildError> {
    let Some(value) = value else {
        return Ok(None);
    };
    value_bytes(&value, limits, budget, path)?;
    Decimal::parse(
        &value,
        limits.max_decimal_digits,
        limits.max_decimal_exponent,
    )
    .map(Some)
    .map_err(|message| BuildError::new(BuildErrorKind::InvalidDecimal, path, message))
}

fn non_empty_values<T>(values: &[T], limits: &Limits, path: &str) -> Result<(), BuildError> {
    if values.is_empty() {
        return Err(BuildError::invalid(path, "condition has no values"));
    }
    count(path, values.len(), limits.max_values_per_condition)
}

fn variable(
    value: &str,
    limits: &Limits,
    budget: &mut Budget,
    path: &str,
) -> Result<String, BuildError> {
    if value.is_empty() {
        return Err(BuildError::invalid(
            path,
            "technical variable name is empty",
        ));
    }
    let normalized = value.to_uppercase();
    if normalized.len() > limits.max_variable_bytes {
        return Err(bound(path, normalized.len(), limits.max_variable_bytes));
    }
    budget.add(normalized.len(), limits, path)?;
    Ok(normalized)
}

fn value_bytes(
    value: &str,
    limits: &Limits,
    budget: &mut Budget,
    path: &str,
) -> Result<(), BuildError> {
    if value.len() > limits.max_value_bytes {
        return Err(bound(path, value.len(), limits.max_value_bytes));
    }
    budget.add(value.len(), limits, path)
}

fn count(path: &str, actual: usize, limit: usize) -> Result<(), BuildError> {
    if actual > limit {
        return Err(bound(path, actual, limit));
    }
    Ok(())
}

fn bound(path: &str, actual: usize, limit: usize) -> BuildError {
    BuildError::new(
        BuildErrorKind::BoundExceeded,
        path,
        format!("value {actual} exceeds limit {limit}"),
    )
}

#[derive(Default)]
struct Budget {
    bytes: usize,
}

impl Budget {
    fn add(&mut self, bytes: usize, limits: &Limits, path: &str) -> Result<(), BuildError> {
        self.bytes = self
            .bytes
            .checked_add(bytes)
            .ok_or_else(|| bound(path, usize::MAX, limits.max_total_rule_bytes))?;
        if self.bytes > limits.max_total_rule_bytes {
            return Err(bound(path, self.bytes, limits.max_total_rule_bytes));
        }
        Ok(())
    }
}
