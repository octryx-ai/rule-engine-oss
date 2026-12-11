#![forbid(unsafe_code)]

//! A small, deterministic final-rule evaluator.
//!
//! The crate evaluates already released values. It deliberately contains no
//! feature derivation, aggregation, matrix or model execution, orchestration,
//! simulation, persistence, networking, tenancy, authentication, or activation.

mod compile;
mod compiled;
mod decimal;
mod errors;
mod evaluate;
mod input;
mod limits;
mod lists;
mod model;
mod number;
mod outcome;
mod transaction;
mod wildcard;

pub use compile::Engine;
pub use errors::{BuildError, BuildErrorKind};
pub use input::{InputValue, Usage};
pub use lists::{CompiledList, CompiledLists, ListLimits, ListMatchMode};
pub use model::{
    Action, CompositeMode, Condition, ConditionExpression, ConditionTerm, ConditionValue, Limits,
    NumberRange, Operator, Rule, RuleSet, SCHEMA_VERSION, Score, ScoreBounds,
};
pub use number::{Number, NumberError};
pub use outcome::{EvaluationError, Outcome, Output, RuleTrace, ScoreContribution, TraceCode};
pub use transaction::{Transaction, TransactionError};

/// Stable identity of the shallow final-rule semantics implemented by this crate.
pub const ENGINE_ID: &str = "canonical-final-rule";

/// Version of the public rule/evaluation contract, independent of host protocols.
pub const ENGINE_CONTRACT_VERSION: u16 = 1;

/// Release-pinnable identity of the exact core artifact used by a host adapter.
pub const CORE_RELEASE_ID: &str = concat!("canonical-rule-engine/", env!("CARGO_PKG_VERSION"));

/// Supplies membership for versioned lists already staged beside a rule set.
///
/// Implementations must be local and immutable for one evaluation generation.
/// This trait does not authorize a database or network call from the hot path.
pub trait ListMembership {
    /// Reports whether the complete staged generation contains this list.
    fn has_list(&self, list_id: u64) -> bool;

    fn contains(&self, list_id: u64, value: &str) -> bool;
}

/// A list provider that contains no values.
#[derive(Clone, Copy, Debug, Default)]
pub struct EmptyLists;

impl ListMembership for EmptyLists {
    fn has_list(&self, _list_id: u64) -> bool {
        false
    }

    fn contains(&self, _list_id: u64, _value: &str) -> bool {
        false
    }
}
