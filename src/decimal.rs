use std::cmp::Ordering;
use std::fmt;

/// A bounded arbitrary-precision decimal used only for exact comparison.
#[derive(Clone, Eq, PartialEq)]
pub(crate) struct Decimal {
    negative: bool,
    coefficient: Vec<u8>,
    scale: i32,
}

impl Decimal {
    pub(crate) fn parse(input: &str, max_digits: usize, max_exponent: i32) -> Result<Self, String> {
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
        if coefficient.len() > max_digits {
            return Err(format!(
                "'{input}' exceeds the decimal digit limit {max_digits}"
            ));
        }

        let first_non_zero = coefficient.iter().position(|digit| *digit != 0);
        let Some(first_non_zero) = first_non_zero else {
            return Ok(Self::zero());
        };
        coefficient.drain(..first_non_zero);

        let mut scale = fractional_digits
            .checked_sub(exponent)
            .ok_or_else(|| format!("'{input}' has an unsupported scale"))?;
        while coefficient.last() == Some(&0) {
            coefficient.pop();
            scale = scale
                .checked_sub(1)
                .ok_or_else(|| format!("'{input}' has an unsupported scale"))?;
        }

        Ok(Self {
            negative,
            coefficient,
            scale,
        })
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
}
