use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use crate::ListMembership;
use crate::compile::Engine;
use crate::compiled::{CompiledCondition, CompiledExpression, CompiledRule, CompiledValue};
use crate::decimal::Decimal;
use crate::model::{CompositeMode, Operator, ScoreBounds};
use crate::outcome::{EvaluationError, Outcome, Output, RuleTrace, ScoreContribution, TraceCode};
use crate::transaction::Transaction;
use crate::wildcard::{MatchMode, equals_ignore_case};

impl Engine {
    /// Evaluates the ordered rules against one already-calculated transaction.
    ///
    /// # Errors
    ///
    /// Returns [`EvaluationError`] if a transaction built under looser limits
    /// is supplied, a referenced list is absent from the staged generation, or
    /// additive score accumulation would overflow `i64`.
    pub fn evaluate(
        &self,
        transaction: &Transaction,
        lists: &impl ListMembership,
    ) -> Result<Outcome, EvaluationError> {
        if !transaction.fits(&self.limits) {
            return Err(EvaluationError::TransactionExceedsEngineLimits);
        }
        if let Some(list_id) = self
            .referenced_lists
            .iter()
            .find(|list_id| !lists.has_list(**list_id))
        {
            return Err(EvaluationError::MissingList { list_id: *list_id });
        }

        let mut outputs = Vec::new();
        let mut traces = Vec::with_capacity(self.rules.len());
        let mut fired = Vec::new();
        let mut unevaluable = BTreeSet::new();
        let mut actions_applied = false;
        let mut score_positions = BTreeMap::<String, usize>::new();
        let mut score_totals = Vec::<(String, i64)>::new();

        for (ordinal, rule) in self.rules.iter().enumerate() {
            if !rule.active {
                traces.push(simple_trace(ordinal, rule, TraceCode::Inactive, None));
                continue;
            }

            let mut failed_condition = None;
            for (condition_index, condition) in rule.conditions.iter().enumerate() {
                if !transaction.carries(&condition.variable) {
                    unevaluable.insert(condition.variable.clone());
                }
                let result = condition_matches(condition, transaction, lists);
                if !result.matched {
                    failed_condition = Some(condition_index);
                    break;
                }
            }

            if failed_condition.is_some() {
                traces.push(simple_trace(
                    ordinal,
                    rule,
                    TraceCode::ConditionNotMatched,
                    failed_condition,
                ));
                continue;
            }

            if rule.shadow_only {
                traces.push(simple_trace(ordinal, rule, TraceCode::ShadowFired, None));
                continue;
            }

            fired.push(rule.name.clone());
            let score_contributions = rule
                .scores
                .iter()
                .map(|score| ScoreContribution {
                    variable: score.variable.clone(),
                    points: score.points,
                })
                .collect();
            for score in &rule.scores {
                add_score(
                    &mut score_positions,
                    &mut score_totals,
                    &score.variable,
                    score.points,
                )?;
            }
            let applies_actions = !actions_applied;
            if applies_actions {
                actions_applied = true;
                for action in &rule.actions {
                    put_output(&mut outputs, action.variable.clone(), action.value.clone());
                }
            }
            traces.push(RuleTrace {
                ordinal,
                rule_number: rule.number,
                name: rule.name.clone(),
                code: TraceCode::Fired,
                failed_condition: None,
                actions_applied: applies_actions,
                score_contributions,
            });
        }

        for (variable, total) in score_totals {
            let value = clamp(total, self.score_bounds.get(&variable)).to_string();
            put_output(&mut outputs, variable, Some(value));
        }

        Ok(Outcome {
            outputs,
            traces,
            fired,
            unevaluable,
        })
    }
}

fn add_score(
    positions: &mut BTreeMap<String, usize>,
    totals: &mut Vec<(String, i64)>,
    variable: &str,
    points: i64,
) -> Result<(), EvaluationError> {
    let index = if let Some(index) = positions.get(variable) {
        *index
    } else {
        let index = totals.len();
        positions.insert(variable.to_owned(), index);
        totals.push((variable.to_owned(), 0));
        index
    };
    let total = &mut totals[index].1;
    *total = total
        .checked_add(points)
        .ok_or_else(|| EvaluationError::ScoreOverflow {
            variable: variable.to_owned(),
        })?;
    Ok(())
}

fn condition_matches(
    condition: &CompiledCondition,
    transaction: &Transaction,
    lists: &impl ListMembership,
) -> MatchResult {
    if !transaction.has_value(&condition.variable) {
        return if condition.matches_when_absent {
            MatchResult::yes()
        } else {
            MatchResult::no()
        };
    }

    match &condition.expression {
        CompiledExpression::Compare { operator, value } => {
            apply(*operator, value, &condition.variable, transaction, lists)
        }
        CompiledExpression::Composite { mode, terms } => {
            for term in terms {
                let result = apply(
                    term.operator,
                    &term.value,
                    &condition.variable,
                    transaction,
                    lists,
                );
                match mode {
                    CompositeMode::All if !result.matched => return result,
                    CompositeMode::Any if result.matched => return MatchResult::yes(),
                    CompositeMode::Any | CompositeMode::All => {}
                }
            }
            match mode {
                CompositeMode::All => MatchResult::yes(),
                CompositeMode::Any => MatchResult::no(),
            }
        }
    }
}

fn apply(
    operator: Operator,
    value: &CompiledValue,
    variable: &str,
    transaction: &Transaction,
    lists: &impl ListMembership,
) -> MatchResult {
    match operator {
        Operator::EqualsText | Operator::NotEqualsText
            if matches!(value, CompiledValue::ListRef(_)) =>
        {
            membership(value, transaction.text(variable), operator, lists)
        }
        Operator::EqualsText => text(value, transaction.text(variable), MatchMode::Equals),
        Operator::NotEqualsText => {
            negate(&text(value, transaction.text(variable), MatchMode::Equals))
        }
        Operator::ContainsText => text(value, transaction.text(variable), MatchMode::Contains),
        Operator::NotContainsText => negate(&text(
            value,
            transaction.text(variable),
            MatchMode::Contains,
        )),
        Operator::StartsWithText => text(value, transaction.text(variable), MatchMode::StartsWith),
        Operator::NotStartsWithText => negate(&text(
            value,
            transaction.text(variable),
            MatchMode::StartsWith,
        )),
        Operator::EndsWithText => text(value, transaction.text(variable), MatchMode::EndsWith),
        Operator::NotEndsWithText => negate(&text(
            value,
            transaction.text(variable),
            MatchMode::EndsWith,
        )),
        Operator::IsEmptyText | Operator::IsEmptyList => empty(transaction.text(variable), true),
        Operator::IsNotEmptyText => empty(transaction.text(variable), false),
        Operator::EqualsNumber => {
            number_compare(value, transaction.number(variable), Ordering::is_eq)
        }
        Operator::NotEqualsNumber => {
            number_compare(value, transaction.number(variable), |c| !c.is_eq())
        }
        Operator::LessThanNumber => {
            number_compare(value, transaction.number(variable), Ordering::is_lt)
        }
        Operator::LessThanOrEqualNumber => {
            number_compare(value, transaction.number(variable), |c| !c.is_gt())
        }
        Operator::GreaterThanNumber => {
            number_compare(value, transaction.number(variable), Ordering::is_gt)
        }
        Operator::GreaterThanOrEqualNumber => {
            number_compare(value, transaction.number(variable), |c| !c.is_lt())
        }
        Operator::ElementOfNumber => in_range(value, transaction.number(variable)),
        Operator::NotElementOfNumber => negate(&in_range(value, transaction.number(variable))),
        Operator::ElementOfList | Operator::NotElementOfList | Operator::EqualsOption => {
            membership(value, transaction.text(variable), operator, lists)
        }
    }
}

fn text(value: &CompiledValue, actual: Option<&str>, mode: MatchMode) -> MatchResult {
    if matches!(value, CompiledValue::ListRef(_)) {
        return MatchResult::no();
    }
    let Some(actual) = actual else {
        return MatchResult::no();
    };
    let CompiledValue::Text(values) = value else {
        return MatchResult::no();
    };
    if values
        .iter()
        .any(|candidate| candidate.matches(actual, mode))
    {
        return MatchResult::yes();
    }
    MatchResult::no()
}

fn number_compare(
    value: &CompiledValue,
    actual: Option<&Decimal>,
    holds: impl Fn(Ordering) -> bool,
) -> MatchResult {
    let Some(actual) = actual else {
        return MatchResult::no();
    };
    let CompiledValue::Number(ranges) = value else {
        return MatchResult::no();
    };
    if ranges.iter().any(|range| {
        range
            .low
            .as_ref()
            .or(range.high.as_ref())
            .is_some_and(|bound| holds(actual.cmp(bound)))
    }) {
        return MatchResult::yes();
    }
    MatchResult::no()
}

fn in_range(value: &CompiledValue, actual: Option<&Decimal>) -> MatchResult {
    let Some(actual) = actual else {
        return MatchResult::no();
    };
    let CompiledValue::Number(ranges) = value else {
        return MatchResult::no();
    };
    if ranges.iter().any(|range| {
        let above_low = range.low.as_ref().is_none_or(|low| actual >= low);
        let below_high = range.high.as_ref().is_none_or(|high| actual <= high);
        above_low && below_high
    }) {
        return MatchResult::yes();
    }
    MatchResult::no()
}

fn membership(
    value: &CompiledValue,
    actual: Option<&str>,
    operator: Operator,
    lists: &impl ListMembership,
) -> MatchResult {
    let Some(actual) = actual else {
        return MatchResult::no();
    };
    let found = match value {
        CompiledValue::Entries(values) => {
            values.iter().any(|entry| equals_ignore_case(actual, entry))
        }
        CompiledValue::ListRef(list_id) => lists.contains(*list_id, actual),
        _ => false,
    };
    let positive = matches!(
        operator,
        Operator::ElementOfList | Operator::EqualsOption | Operator::EqualsText
    );
    if found == positive {
        MatchResult::yes()
    } else {
        MatchResult::no()
    }
}

fn empty(actual: Option<&str>, want_empty: bool) -> MatchResult {
    // A carried value without text is a typed number, which is never empty.
    let is_empty = actual.is_some_and(str::is_empty);
    if is_empty == want_empty {
        MatchResult::yes()
    } else {
        MatchResult::no()
    }
}

fn negate(result: &MatchResult) -> MatchResult {
    if result.matched {
        MatchResult::no()
    } else {
        MatchResult::yes()
    }
}

fn clamp(value: i64, bounds: Option<&ScoreBounds>) -> i64 {
    let Some(bounds) = bounds else {
        return value;
    };
    let value = bounds.min.map_or(value, |minimum| value.max(minimum));
    bounds.max.map_or(value, |maximum| value.min(maximum))
}

fn put_output(outputs: &mut Vec<Output>, variable: String, value: Option<String>) {
    if let Some(output) = outputs
        .iter_mut()
        .find(|output| output.variable == variable)
    {
        output.value = value;
    } else {
        outputs.push(Output { variable, value });
    }
}

fn simple_trace(
    ordinal: usize,
    rule: &CompiledRule,
    code: TraceCode,
    failed_condition: Option<usize>,
) -> RuleTrace {
    RuleTrace {
        ordinal,
        rule_number: rule.number,
        name: rule.name.clone(),
        code,
        failed_condition,
        actions_applied: false,
        score_contributions: Vec::new(),
    }
}

struct MatchResult {
    matched: bool,
}

impl MatchResult {
    const fn yes() -> Self {
        Self { matched: true }
    }

    const fn no() -> Self {
        Self { matched: false }
    }
}
