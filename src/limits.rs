use crate::errors::BuildError;
use crate::model::Limits;

pub(crate) fn validate_limits(limits: &Limits) -> Result<(), BuildError> {
    let maxima = Limits::default();
    let bounded = [
        ("max_rules", limits.max_rules, maxima.max_rules),
        (
            "max_conditions_per_rule",
            limits.max_conditions_per_rule,
            maxima.max_conditions_per_rule,
        ),
        (
            "max_actions_per_rule",
            limits.max_actions_per_rule,
            maxima.max_actions_per_rule,
        ),
        (
            "max_scores_per_rule",
            limits.max_scores_per_rule,
            maxima.max_scores_per_rule,
        ),
        (
            "max_composite_terms",
            limits.max_composite_terms,
            maxima.max_composite_terms,
        ),
        (
            "max_values_per_condition",
            limits.max_values_per_condition,
            maxima.max_values_per_condition,
        ),
        (
            "max_transaction_values",
            limits.max_transaction_values,
            maxima.max_transaction_values,
        ),
        (
            "max_variable_bytes",
            limits.max_variable_bytes,
            maxima.max_variable_bytes,
        ),
        (
            "max_name_bytes",
            limits.max_name_bytes,
            maxima.max_name_bytes,
        ),
        (
            "max_value_bytes",
            limits.max_value_bytes,
            maxima.max_value_bytes,
        ),
        (
            "max_total_rule_bytes",
            limits.max_total_rule_bytes,
            maxima.max_total_rule_bytes,
        ),
        (
            "max_decimal_digits",
            limits.max_decimal_digits,
            maxima.max_decimal_digits,
        ),
    ];
    for (name, value, maximum) in bounded {
        if value == 0 {
            return Err(BuildError::invalid(name, "limit must be positive"));
        }
        if value > maximum {
            return Err(BuildError::invalid(
                name,
                format!("limit {value} exceeds the v1 maximum {maximum}"),
            ));
        }
    }
    if limits.max_decimal_exponent < 0 {
        return Err(BuildError::invalid(
            "max_decimal_exponent",
            "limit must be non-negative",
        ));
    }
    if limits.max_decimal_exponent > maxima.max_decimal_exponent {
        return Err(BuildError::invalid(
            "max_decimal_exponent",
            format!(
                "limit {} exceeds the v1 maximum {}",
                limits.max_decimal_exponent, maxima.max_decimal_exponent
            ),
        ));
    }
    Ok(())
}
