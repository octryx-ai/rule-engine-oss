use std::collections::BTreeMap;
use std::fmt;

use crate::decimal::Decimal;
use crate::input::{InputValue, Usage};
use crate::model::Limits;
use crate::number::Number;

#[derive(Clone, Debug)]
pub struct Transaction {
    values: BTreeMap<String, Option<TransactionValue>>,
    total_bytes: usize,
    longest_variable: usize,
    longest_value: usize,
}

#[derive(Clone, Debug)]
struct TransactionValue {
    text: Option<String>,
    number: Option<Decimal>,
    bytes: usize,
    longest: usize,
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
        let entries = entries
            .into_iter()
            .map(|(variable, value)| (variable, value.map(InputValue::Text)))
            .collect();
        Self::from_values(entries, limits, &BTreeMap::new())
    }

    /// Creates one bounded transaction from typed values.
    ///
    /// `usage` reports how the active rules of the calling engine read each
    /// normalized variable. A pure [`InputValue::Number`] is refused for a
    /// variable that an active rule reads as text, so a text operator never has
    /// to interpret a number.
    pub(crate) fn from_values(
        entries: Vec<(String, Option<InputValue>)>,
        limits: &Limits,
        usage: &BTreeMap<String, Usage>,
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
                Some(value) => Some(store(&variable, &normalized, value, limits, usage)?),
                None => None,
            };

            longest_variable = longest_variable.max(normalized.len());
            longest_value = longest_value.max(stored.as_ref().map_or(0, |entry| entry.longest));
            total_bytes = total_bytes
                .checked_add(normalized.len())
                .and_then(|total| total.checked_add(stored.as_ref().map_or(0, |entry| entry.bytes)))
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
            .and_then(|entry| entry.text.as_deref())
    }

    pub(crate) fn number(&self, variable: &str) -> Option<&Decimal> {
        self.values
            .get(&variable.to_uppercase())
            .and_then(Option::as_ref)
            .and_then(|entry| entry.number.as_ref())
    }
}

/// Bounds one typed value and splits it into its text and number reading.
fn store(
    variable: &str,
    normalized: &str,
    value: InputValue,
    limits: &Limits,
    usage: &BTreeMap<String, Usage>,
) -> Result<TransactionValue, TransactionError> {
    let (text, number, bytes, longest) = match value {
        InputValue::Text(text) => {
            let bytes = bounded_text(variable, &text, limits)?;
            let number = Decimal::parse(
                &text,
                limits.max_decimal_digits,
                limits.max_decimal_exponent,
            )
            .ok();
            (Some(text), number, bytes, bytes)
        }
        InputValue::Number(number) => {
            if usage.get(normalized).is_some_and(|reads| reads.text) {
                return Err(TransactionError::new(format!(
                    "transaction value '{variable}' is a number but an active rule reads it as text"
                )));
            }
            let bytes = bounded_number(variable, &number, limits)?;
            (None, Some(number.decimal().clone()), bytes, bytes)
        }
        InputValue::Both { text, number } => {
            let text_bytes = bounded_text(variable, &text, limits)?;
            let number_bytes = bounded_number(variable, &number, limits)?;
            (
                Some(text),
                Some(number.decimal().clone()),
                text_bytes + number_bytes,
                text_bytes.max(number_bytes),
            )
        }
    };
    Ok(TransactionValue {
        text,
        number,
        bytes,
        longest,
    })
}

fn bounded_text(variable: &str, text: &str, limits: &Limits) -> Result<usize, TransactionError> {
    if text.len() > limits.max_value_bytes {
        return Err(TransactionError::new(format!(
            "transaction value '{variable}' exceeds the byte limit {}",
            limits.max_value_bytes
        )));
    }
    Ok(text.len())
}

/// Bounds one number by its source digits and exponent, then by the byte
/// length of its canonical plain notation.
fn bounded_number(
    variable: &str,
    number: &Number,
    limits: &Limits,
) -> Result<usize, TransactionError> {
    if !number.fits(limits) {
        return Err(TransactionError::new(format!(
            "transaction number '{variable}' exceeds the decimal limits {} digits and exponent {}",
            limits.max_decimal_digits, limits.max_decimal_exponent
        )));
    }
    let bytes = number.to_plain_string().len();
    if bytes > limits.max_value_bytes {
        return Err(TransactionError::new(format!(
            "transaction value '{variable}' exceeds the byte limit {}",
            limits.max_value_bytes
        )));
    }
    Ok(bytes)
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
    use std::collections::BTreeMap;

    use crate::input::{InputValue, Usage};
    use crate::model::Limits;
    use crate::number::Number;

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

    #[test]
    fn a_typed_number_carries_a_value_without_text() {
        let transaction = Transaction::from_values(
            vec![(
                "amount".to_owned(),
                Some(InputValue::Number(Number::from_i64(200))),
            )],
            &Limits::default(),
            &BTreeMap::new(),
        )
        .expect("transaction must be valid");
        assert!(transaction.has_value("AMOUNT"));
        assert_eq!(transaction.text("AMOUNT"), None);
        assert!(transaction.number("AMOUNT").is_some());
    }

    #[test]
    fn a_number_is_refused_for_a_variable_read_as_text() {
        let usage = BTreeMap::from([(
            "AMOUNT".to_owned(),
            Usage {
                text: true,
                number: false,
            },
        )]);
        let result = Transaction::from_values(
            vec![(
                "amount".to_owned(),
                Some(InputValue::Number(Number::from_i64(200))),
            )],
            &Limits::default(),
            &usage,
        );
        assert!(result.is_err());
    }
}
