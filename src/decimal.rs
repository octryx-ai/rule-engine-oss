use std::cmp::Ordering;
use std::fmt;

/// A bounded arbitrary-precision decimal used only for exact comparison.
#[derive(Clone, Eq, PartialEq)]
pub(crate) struct Decimal {
    negative: bool,
    coefficient: Vec<u8>,
    scale: i32,
}

/// The digit count and exponent of the text a decimal was built from.
///
/// The decimal limits bound that text, not the normalized value, so a typed
/// number keeps these two numbers to be bounded exactly like text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DecimalSource {
    pub(crate) digits: usize,
    pub(crate) exponent: i32,
}

impl Decimal {
    pub(crate) fn parse(input: &str, max_digits: usize, max_exponent: i32) -> Result<Self, String> {
        Self::parse_source(input, max_digits, max_exponent).map(|(decimal, _)| decimal)
    }

    pub(crate) fn parse_source(
        input: &str,
        max_digits: usize,
        max_exponent: i32,
    ) -> Result<(Self, DecimalSource), String> {
        let input = input.trim();
        if input.is_empty() {
            return Err("the decimal is empty".to_owned());
        }

        let (negative, unsigned) = if let Some(rest) = input.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = input.strip_prefix('+') {
            (false, rest)
        } else {
            (false, input)
        };
        if unsigned.is_empty() {
            return Err(format!("'{input}' is not a decimal"));
        }

        let mut exponent_parts = unsigned.split(['e', 'E']);
        let mantissa = exponent_parts.next().unwrap_or_default();
        let exponent_text = exponent_parts.next();
        if exponent_parts.next().is_some() {
            return Err(format!("'{input}' is not a decimal"));
        }
        let exponent = match exponent_text {
            Some("") => return Err(format!("'{input}' has no exponent value")),
            Some(text) => text
                .parse::<i32>()
                .map_err(|_| format!("'{input}' has an invalid exponent"))?,
            None => 0,
        };
        if exponent.unsigned_abs() > max_exponent.unsigned_abs() {
            return Err(format!(
                "'{input}' exceeds the decimal exponent limit {max_exponent}"
            ));
        }

        let mut coefficient = Vec::with_capacity(mantissa.len());
        let mut seen_dot = false;
        let mut fractional_digits = 0_i32;
        for byte in mantissa.bytes() {
            match byte {
                b'.' if !seen_dot => seen_dot = true,
                b'0'..=b'9' => {
                    coefficient.push(byte - b'0');
                    if seen_dot {
                        fractional_digits = fractional_digits
                            .checked_add(1)
                            .ok_or_else(|| format!("'{input}' has too many fractional digits"))?;
                    }
                }
                _ => return Err(format!("'{input}' is not a decimal")),
            }
        }
        if coefficient.is_empty() {
            return Err(format!("'{input}' is not a decimal"));
        }
        let digits = coefficient.len();
        if digits > max_digits {
            return Err(format!(
                "'{input}' exceeds the decimal digit limit {max_digits}"
            ));
        }
        let source = DecimalSource { digits, exponent };

        let first_non_zero = coefficient.iter().position(|digit| *digit != 0);
        let Some(first_non_zero) = first_non_zero else {
            return Ok((Self::zero(), source));
        };
        coefficient.drain(..first_non_zero);

        let scale = fractional_digits
            .checked_sub(exponent)
            .ok_or_else(|| format!("'{input}' has an unsupported scale"))?;
        // Normalizing lowers the scale once per stripped trailing zero.
        let trailing_zeros = coefficient
            .iter()
            .rev()
            .take_while(|digit| **digit == 0)
            .count();
        if scale
            .checked_sub(i32::try_from(trailing_zeros).unwrap_or(i32::MAX))
            .is_none()
        {
            return Err(format!("'{input}' has an unsupported scale"));
        }

        Ok((Self::from_digits(negative, coefficient, scale), source))
    }

    /// Builds the normalized decimal of already bounded digits.
    ///
    /// The scale is lowered once per stripped trailing zero. It saturates
    /// instead of overflowing, because a caller that bounds its digits cannot
    /// reach the saturation.
    pub(crate) fn from_digits(negative: bool, mut coefficient: Vec<u8>, mut scale: i32) -> Self {
        let Some(first_non_zero) = coefficient.iter().position(|digit| *digit != 0) else {
            return Self::zero();
        };
        coefficient.drain(..first_non_zero);
        while coefficient.last() == Some(&0) {
            coefficient.pop();
            scale = scale.saturating_sub(1);
        }

        Self {
            negative,
            coefficient,
            scale,
        }
    }

    fn zero() -> Self {
        Self {
            negative: false,
            coefficient: vec![0],
            scale: 0,
        }
    }

    fn magnitude_cmp(&self, other: &Self) -> Ordering {
        let self_integer_digits = i64::try_from(self.coefficient.len())
            .unwrap_or(i64::MAX)
            .saturating_sub(i64::from(self.scale));
        let other_integer_digits = i64::try_from(other.coefficient.len())
            .unwrap_or(i64::MAX)
            .saturating_sub(i64::from(other.scale));
        match self_integer_digits.cmp(&other_integer_digits) {
            Ordering::Equal => {}
            ordering => return ordering,
        }

        let width = self.coefficient.len().max(other.coefficient.len());
        for index in 0..width {
            let left = self.coefficient.get(index).copied().unwrap_or(0);
            let right = other.coefficient.get(index).copied().unwrap_or(0);
            match left.cmp(&right) {
                Ordering::Equal => {}
                ordering => return ordering,
            }
        }
        Ordering::Equal
    }

    pub(crate) fn to_plain_string(&self) -> String {
        if self.coefficient == [0] {
            return "0".to_owned();
        }
        let mut output = String::new();
        if self.negative {
            output.push('-');
        }

        if self.scale <= 0 {
            for digit in &self.coefficient {
                output.push(char::from(b'0' + *digit));
            }
            for _ in 0..self.scale.unsigned_abs() {
                output.push('0');
            }
            return output;
        }

        let scale = usize::try_from(self.scale).unwrap_or(usize::MAX);
        if scale >= self.coefficient.len() {
            output.push_str("0.");
            for _ in 0..(scale - self.coefficient.len()) {
                output.push('0');
            }
            for digit in &self.coefficient {
                output.push(char::from(b'0' + *digit));
            }
            return output;
        }

        let decimal_at = self.coefficient.len() - scale;
        for (index, digit) in self.coefficient.iter().enumerate() {
            if index == decimal_at {
                output.push('.');
            }
            output.push(char::from(b'0' + *digit));
        }
        output
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.coefficient == [0] && other.coefficient == [0] {
            return Ordering::Equal;
        }
        match self.negative.cmp(&other.negative) {
            Ordering::Less => Ordering::Greater,
            Ordering::Greater => Ordering::Less,
            Ordering::Equal if self.negative => self.magnitude_cmp(other).reverse(),
            Ordering::Equal => self.magnitude_cmp(other),
        }
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Debug for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_plain_string())
    }
}

#[cfg(test)]
mod tests {
    use super::Decimal;

    fn decimal(value: &str) -> Decimal {
        Decimal::parse(value, 128, 128).expect("test decimal must parse")
    }

    #[test]
    fn compares_scale_without_floating_point() {
        assert_eq!(decimal("1.0"), decimal("1.00"));
        assert!(decimal("0.10000000000000000001") > decimal("0.1"));
        assert!(decimal("-10") < decimal("-2"));
        assert_eq!(decimal("2E+2"), decimal("200"));
    }

    #[test]
    fn writes_normalized_plain_text() {
        assert_eq!(decimal("-0").to_plain_string(), "0");
        assert_eq!(decimal("001.2300").to_plain_string(), "1.23");
        assert_eq!(decimal("1e-3").to_plain_string(), "0.001");
    }

    #[test]
    fn reports_the_digits_and_exponent_of_its_source_text() {
        let (_, source) = Decimal::parse_source("001.2300e-2", 128, 128).expect("must parse");
        assert_eq!(source.digits, 7);
        assert_eq!(source.exponent, -2);
    }

    #[test]
    fn bounded_digits_normalize_like_parsed_text() {
        let digits = |text: &str| text.bytes().map(|byte| byte - b'0').collect::<Vec<u8>>();
        assert_eq!(
            Decimal::from_digits(false, digits("100"), 0),
            decimal("100")
        );
        assert_eq!(
            Decimal::from_digits(true, digits("1200"), 0),
            decimal("-12e2")
        );
        assert_eq!(Decimal::from_digits(true, digits("0"), 0), decimal("0"));
        assert_eq!(Decimal::from_digits(false, digits("15"), 1), decimal("1.5"));
    }
}
