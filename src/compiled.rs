use std::collections::BTreeSet;

use crate::decimal::Decimal;
use crate::model::{CompositeMode, Operator};
use crate::wildcard::TextMatcher;

#[derive(Clone, Debug)]
pub(crate) struct CompiledRule {
    pub(crate) name: Option<String>,
    pub(crate) number: Option<i32>,
    pub(crate) active: bool,
    pub(crate) conditions: Vec<CompiledCondition>,
    pub(crate) actions: Vec<CompiledAction>,
    pub(crate) scores: Vec<CompiledScore>,
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledCondition {
    pub(crate) variable: String,
    pub(crate) matches_when_absent: bool,
    pub(crate) expression: CompiledExpression,
}

#[derive(Clone, Debug)]
pub(crate) enum CompiledExpression {
    Compare {
        operator: Operator,
        value: CompiledValue,
    },
    Composite {
        mode: CompositeMode,
        terms: Vec<CompiledTerm>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledTerm {
    pub(crate) operator: Operator,
    pub(crate) value: CompiledValue,
}

#[derive(Clone, Debug)]
pub(crate) enum CompiledValue {
    None,
    Text(Vec<TextMatcher>),
    Number(Vec<CompiledRange>),
    Entries(Vec<String>),
    ListRef(u64),
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledRange {
    pub(crate) low: Option<Decimal>,
    pub(crate) high: Option<Decimal>,
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledAction {
    pub(crate) variable: String,
    pub(crate) value: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledScore {
    pub(crate) variable: String,
    pub(crate) points: i64,
}

pub(crate) fn referenced_lists(rules: &[CompiledRule]) -> BTreeSet<u64> {
    let mut list_ids = BTreeSet::new();
    for condition in rules.iter().flat_map(|rule| &rule.conditions) {
        match &condition.expression {
            CompiledExpression::Compare { value, .. } => collect_list_ref(value, &mut list_ids),
            CompiledExpression::Composite { terms, .. } => {
                for term in terms {
                    collect_list_ref(&term.value, &mut list_ids);
                }
            }
        }
    }
    list_ids
}

fn collect_list_ref(value: &CompiledValue, list_ids: &mut BTreeSet<u64>) {
    if let CompiledValue::ListRef(list_id) = value {
        list_ids.insert(*list_id);
    }
}
