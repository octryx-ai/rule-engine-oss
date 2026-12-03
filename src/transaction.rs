use std::collections::BTreeMap;
use std::fmt;

use crate::decimal::Decimal;
use crate::model::Limits;

#[derive(Clone, Debug)]
pub struct Transaction {
    values: BTreeMap<String, Option<TransactionValue>>,
    total_bytes: usize,
    longest_variable: usize,
    longest_value: usize,
}

#[derive(Clone, Debug)]
struct TransactionValue {
    text: String,
    number: Option<Decimal>,
}

impl Transaction {
    /// Creates one bounded transaction from technical-name/value pairs.
    ///
    /// `None` is retained as a carried null. It is absent for condition
    /// matching but remains distinguishable in the `unevaluable` report from a
    /// technical name that the transaction did not carry at all.
    ///
    /// # Errors
    ///
    /// Returns [`TransactionError`] when variables collide after case
    /// normalization or any declared transaction bound is exceeded.
    pub fn new(
        entries: Vec<(String, Option<String>)>,
        limits: &Limits,
    ) -> Result<Self, TransactionError> {
        if entries.len() > limits.max_transaction_values {
            return Err(TransactionError::new(format!(
                "transaction has {} values; the limit is {}",
                entries.len(),
                limits.max_transaction_values
            )));
        }

        let mut values = BTreeMap::new();
        let mut total_bytes = 0_usize;
        let mut longest_variable = 0_usize;
        let mut longest_value = 0_usize;
        for (variable, value) in entries {
            if variable.is_empty() {
                return Err(TransactionError::new(
                    "transaction contains an empty technical name".to_owned(),
                ));
            }
            let normalized = variable.to_uppercase();
            if normalized.len() > limits.max_variable_bytes {
                return Err(TransactionError::new(format!(
                    "transaction variable '{variable}' exceeds the byte limit {}",
                    limits.max_variable_bytes
                )));
            }
            if values.contains_key(&normalized) {
                return Err(TransactionError::new(format!(
                    "transaction repeats variable '{variable}' after case normalization"
                )));
            }

            let stored = match value {
                Some(text) => {
                    if text.len() > limits.max_value_bytes {
                        return Err(TransactionError::new(format!(
                            "transaction value '{variable}' exceeds the byte limit {}",
                            limits.max_value_bytes
                        )));
                    }
                    longest_value = longest_value.max(text.len());
                    let number = Decimal::parse(
                        &text,
                        limits.max_decimal_digits,
                        limits.max_decimal_exponent,
                    )
                    .ok();
                    Some(TransactionValue { text, number })
                }
                None => None,
            };

            longest_variable = longest_variable.max(normalized.len());
            total_bytes = total_bytes
                .checked_add(normalized.len())
                .and_then(|total| {
                    total.checked_add(stored.as_ref().map_or(0, |entry| entry.text.len()))
                })
                .ok_or_else(|| {
                    TransactionError::new("transaction byte count overflowed".to_owned())
                })?;
            if total_bytes > limits.max_total_rule_bytes {
                return Err(TransactionError::new(format!(
                    "transaction exceeds the aggregate byte limit {}",
                    limits.max_total_rule_bytes
                )));
            }
            values.insert(normalized, stored);
        }

        Ok(Self {
            values,
            total_bytes,
            longest_variable,
            longest_value,
        })
    }

    pub(crate) fn fits(&self, limits: &Limits) -> bool {
        self.values.len() <= limits.max_transaction_values
            && self.longest_variable <= limits.max_variable_bytes
            && self.longest_value <= limits.max_value_bytes
            && self.total_bytes <= limits.max_total_rule_bytes
    }

    pub(crate) fn carries(&self, variable: &str) -> bool {
        self.values.contains_key(&variable.to_uppercase())
    }

    pub(crate) fn has_value(&self, variable: &str) -> bool {
        self.values
            .get(&variable.to_uppercase())
            .is_some_and(Option::is_some)
    }

    pub(crate) fn text(&self, variable: &str) -> Option<&str> {
        self.values
            .get(&variable.to_uppercase())
            .and_then(Option::as_ref)
            .map(|entry| entry.text.as_str())
    }

    pub(crate) fn number(&self, variable: &str) -> Option<&Decimal> {
        self.values
            .get(&variable.to_uppercase())
            .and_then(Option::as_ref)
            .and_then(|entry| entry.number.as_ref())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransactionError {
    message: String,
}

impl TransactionError {
    fn new(message: String) -> Self {
        Self { message }
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for TransactionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for TransactionError {}

#[cfg(test)]
mod tests {
    use crate::model::Limits;

    use super::Transaction;

    #[test]
    fn keys_ignore_case_but_null_remains_carried() {
        let transaction = Transaction::new(vec![("amount".to_owned(), None)], &Limits::default())
            .expect("transaction must be valid");
        assert!(transaction.carries("AMOUNT"));
        assert!(!transaction.has_value("AMOUNT"));
    }

    #[test]
    fn ambiguous_case_duplicates_are_refused() {
        let result = Transaction::new(
            vec![
                ("amount".to_owned(), Some("1".to_owned())),
                ("AMOUNT".to_owned(), Some("2".to_owned())),
            ],
            &Limits::default(),
        );
        assert!(result.is_err());
    }
}
