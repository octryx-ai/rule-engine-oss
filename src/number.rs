use std::fmt;

use crate::decimal::{Decimal, DecimalSource};
use crate::model::Limits;

/// An exact decimal that a host supplies as a rule input.
///
/// A `Number` carries the value only; the engine never parses text for it. It
/// remembers the digit count and exponent of the text it was built from, so an
/// engine with tightened decimal limits bounds it exactly like text.
///
/// Every `Number` is built inside the v1 decimal envelope of
/// [`Limits::default`]: the digits and exponent of its source text never
/// exceed those maxima.
#[derive(Clone, Debug, Eq)]
pub struct Number {
    value: Decimal,
    source: DecimalSource,
}

impl Number {
    /// Parses one decimal text exactly as the engine parses a text input.
    ///
    /// # Errors
    ///
    /// Returns [`NumberError`] when the text is not a decimal or leaves the v1
    /// decimal envelope of [`Limits::default`].
    pub fn parse(input: &str) -> Result<Self, NumberError> {
        let maxima = Limits::default();
        Decimal::parse_source(
            input,
            maxima.max_decimal_digits,
            maxima.max_decimal_exponent,
        )
        .map(|(value, source)| Self { value, source })
        .map_err(NumberError::new)
    }

    /// Builds the exact decimal of one integer.
    ///
    /// An `i64` has at most 19 digits and no exponent, so this cannot fail.
    #[must_use]
    pub fn from_i64(value: i64) -> Self {
        let digits = value.unsigned_abs().to_string();
        let source = DecimalSource {
            digits: digits.len(),
            exponent: 0,
        };
        let coefficient = digits.bytes().map(|byte| byte - b'0').collect();
        Self {
            value: Decimal::from_digits(value < 0, coefficient, 0),
            source,
        }
    }

    /// Builds the exact decimal of the shortest round-trip form of `value`.
    ///
    /// The digits are those of Rust's `{:?}` for `f64`, which are also the
    /// digits of Python's `repr`; the value is that shortest form, not the
    /// full binary expansion of the `f64`.
    ///
    /// # Errors
    ///
    /// Returns [`NumberError`] for `NaN`, `±inf` and every value whose shortest
    /// round-trip form leaves the v1 decimal envelope.
    pub fn from_f64(value: f64) -> Result<Self, NumberError> {
        Self::parse(&format!("{value:?}"))
    }

    /// Writes the canonical plain notation: no exponent, no redundant zeros.
    #[must_use]
    pub fn to_plain_string(&self) -> String {
        self.value.to_plain_string()
    }

    pub(crate) fn decimal(&self) -> &Decimal {
        &self.value
    }

    /// Reports whether the source text of this number fits these limits.
    pub(crate) fn fits(&self, limits: &Limits) -> bool {
        self.source.digits <= limits.max_decimal_digits
            && self.source.exponent.unsigned_abs() <= limits.max_decimal_exponent.unsigned_abs()
    }
}

impl PartialEq for Number {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

/// The reason a [`Number`] could not be built.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NumberError {
    message: String,
}

impl NumberError {
    fn new(message: String) -> Self {
        Self { message }
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for NumberError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for NumberError {}
