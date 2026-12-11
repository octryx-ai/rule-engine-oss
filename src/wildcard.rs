#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MatchMode {
    Equals,
    Contains,
    StartsWith,
    EndsWith,
}

#[derive(Clone, Debug)]
pub(crate) enum TextMatcher {
    Literal { original: String, lower: String },
    Wildcard(Pattern),
}

impl TextMatcher {
    pub(crate) fn compile(value: &str, max_bytes: usize) -> Result<Self, String> {
        if value.len() > max_bytes {
            return Err(format!("text value exceeds the byte limit {max_bytes}"));
        }
        if contains_wildcard(value) {
            let pattern = Pattern::compile(value)?;
            Ok(Self::Wildcard(pattern))
        } else {
            Ok(Self::Literal {
                original: value.to_owned(),
                lower: value.to_lowercase(),
            })
        }
    }

    pub(crate) fn matches(&self, actual: &str, mode: MatchMode) -> bool {
        match self {
            Self::Literal { original, lower } => match mode {
                MatchMode::Equals => equals_ignore_case(actual, original),
                MatchMode::Contains => actual.to_lowercase().contains(lower),
                MatchMode::StartsWith => actual.to_lowercase().starts_with(lower),
                MatchMode::EndsWith => actual.to_lowercase().ends_with(lower),
            },
            Self::Wildcard(pattern) => pattern.matches(&actual.to_lowercase(), mode),
        }
    }
}

/// Mirrors Java's character-wise `equalsIgnoreCase` rather than full Unicode
/// case folding. That distinction matters for characters such as dotted I.
pub(crate) fn equals_ignore_case(left: &str, right: &str) -> bool {
    let mut left = left.chars();
    let mut right = right.chars();
    loop {
        match (left.next(), right.next()) {
            (None, None) => return true,
            (Some(left), Some(right)) if same_ignoring_case(left, right) => {}
            _ => return false,
        }
    }
}

fn same_ignoring_case(left: char, right: char) -> bool {
    if left == right {
        return true;
    }
    let left_upper = simple_uppercase(left);
    let right_upper = simple_uppercase(right);
    left_upper == right_upper || simple_lowercase(left_upper) == simple_lowercase(right_upper)
}

pub(crate) fn simple_case_fold_key(value: &str) -> String {
    value
        .chars()
        .map(|character| simple_lowercase(simple_uppercase(character)))
        .collect()
}

fn simple_uppercase(value: char) -> char {
    let mut mapped = value.to_uppercase();
    let first = mapped.next().unwrap_or(value);
    if mapped.next().is_none() {
        first
    } else {
        value
    }
}

fn simple_lowercase(value: char) -> char {
    value.to_lowercase().next().unwrap_or(value)
}

#[derive(Clone, Debug)]
pub(crate) struct Pattern {
    tokens: Vec<Token>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Token {
    Literal(char),
    AnySequence,
    AnyCharacter,
    Digit,
}

impl Pattern {
    pub(crate) fn compile(value: &str) -> Result<Self, String> {
        let lower = value.to_lowercase();
        let mut characters = lower.chars();
        let mut tokens = Vec::with_capacity(lower.chars().count());
        while let Some(character) = characters.next() {
            match character {
                '\\' => {
                    let Some(escaped) = characters.next() else {
                        return Err(invalid_escape(value));
                    };
                    if !matches!(escaped, '*' | '?' | '#' | '\\') {
                        return Err(invalid_escape(value));
                    }
                    tokens.push(Token::Literal(escaped));
                }
                '*' => {
                    if tokens.last() != Some(&Token::AnySequence) {
                        tokens.push(Token::AnySequence);
                    }
                }
                '?' => tokens.push(Token::AnyCharacter),
                '#' => tokens.push(Token::Digit),
                literal => tokens.push(Token::Literal(literal)),
            }
        }
        Ok(Self { tokens })
    }

    pub(crate) fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    pub(crate) fn matches(&self, actual_lower: &str, mode: MatchMode) -> bool {
        let actual: Vec<char> = actual_lower.chars().collect();
        if mode == MatchMode::EndsWith {
            return self.ends_with_like_java(&actual);
        }
        let can_start_anywhere = mode == MatchMode::Contains;
        let mut previous = vec![can_start_anywhere; actual.len() + 1];
        if !can_start_anywhere {
            previous[0] = true;
        }

        for token in &self.tokens {
            let mut next = vec![false; actual.len() + 1];
            if token == &Token::AnySequence {
                next[0] = previous[0];
            }
            for index in 1..=actual.len() {
                next[index] = match token {
                    Token::AnySequence => {
                        previous[index] || (is_dot_character(actual[index - 1]) && next[index - 1])
                    }
                    Token::AnyCharacter => {
                        previous[index - 1] && is_dot_character(actual[index - 1])
                    }
                    Token::Digit => previous[index - 1] && actual[index - 1].is_ascii_digit(),
                    Token::Literal(expected) => {
                        previous[index - 1] && actual[index - 1] == *expected
                    }
                };
            }
            previous = next;
        }

        match mode {
            MatchMode::Equals => previous[actual.len()],
            MatchMode::Contains | MatchMode::StartsWith => previous.into_iter().any(|value| value),
            MatchMode::EndsWith => false,
        }
    }

    fn ends_with_like_java(&self, actual: &[char]) -> bool {
        let mut search_start = 0;
        while search_start <= actual.len() {
            let Some((start, end)) = self.find_from(actual, search_start) else {
                return false;
            };
            if end == actual.len() {
                return true;
            }
            search_start = if end > start { end } else { start + 1 };
        }
        false
    }

    fn find_from(&self, actual: &[char], search_start: usize) -> Option<(usize, usize)> {
        for start in search_start..=actual.len() {
            if let Some(end) = self.greedy_end_at(actual, start) {
                return Some((start, end));
            }
        }
        None
    }

    fn greedy_end_at(&self, actual: &[char], start: usize) -> Option<usize> {
        let mut previous = vec![false; actual.len() + 1];
        previous[start] = true;
        for token in &self.tokens {
            let mut next = vec![false; actual.len() + 1];
            if token == &Token::AnySequence {
                next[start] = previous[start];
            }
            for index in (start + 1)..=actual.len() {
                next[index] = match token {
                    Token::AnySequence => {
                        previous[index] || (is_dot_character(actual[index - 1]) && next[index - 1])
                    }
                    Token::AnyCharacter => {
                        previous[index - 1] && is_dot_character(actual[index - 1])
                    }
                    Token::Digit => previous[index - 1] && actual[index - 1].is_ascii_digit(),
                    Token::Literal(expected) => {
                        previous[index - 1] && actual[index - 1] == *expected
                    }
                };
            }
            previous = next;
        }
        previous.iter().rposition(|matched| *matched)
    }
}

pub(crate) fn contains_wildcard(value: &str) -> bool {
    let mut escaped = false;
    for character in value.chars() {
        if escaped {
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if matches!(character, '*' | '?' | '#') {
            return true;
        }
    }
    false
}

fn invalid_escape(value: &str) -> String {
    format!(
        "'{value}' has a backslash that escapes nothing; a backslash may only precede *, ?, #, or another backslash"
    )
}

pub(crate) fn is_dot_character(character: char) -> bool {
    !matches!(
        character,
        '\n' | '\r' | '\u{0085}' | '\u{2028}' | '\u{2029}'
    )
}

#[cfg(test)]
mod tests {
    use super::{MatchMode, TextMatcher};

    fn matcher(value: &str) -> TextMatcher {
        TextMatcher::compile(value, 4_096).expect("test pattern must compile")
    }

    #[test]
    fn supports_all_three_wildcards_case_insensitively() {
        assert!(matcher("AC*42").matches("acme42", MatchMode::Equals));
        assert!(matcher("A?C").matches("abc", MatchMode::Equals));
        assert!(matcher("A?C").matches("A😀C", MatchMode::Equals));
        assert!(matcher("52##").matches("5299", MatchMode::Equals));
        assert!(!matcher("52##").matches("52ab", MatchMode::Equals));
    }

    #[test]
    fn preserves_the_four_search_modes() {
        let value = matcher("a*c");
        assert!(value.matches("xxabcyy", MatchMode::Contains));
        assert!(value.matches("abcyy", MatchMode::StartsWith));
        assert!(value.matches("xxabc", MatchMode::EndsWith));
        assert!(!value.matches("xxabcyy", MatchMode::Equals));
    }

    #[test]
    fn ends_with_uses_non_overlapping_java_find_results() {
        assert!(!matcher("a?").matches("aaa", MatchMode::EndsWith));
        assert!(matcher("a?").matches("aaaa", MatchMode::EndsWith));
        assert!(matcher("a*").matches("aba", MatchMode::EndsWith));
    }

    #[test]
    fn escaped_wildcard_is_literal_inside_a_pattern() {
        assert!(matcher("a*\\#").matches("anything#", MatchMode::Equals));
        assert!(TextMatcher::compile("a*\\d", 100).is_err());
    }

    #[test]
    fn a_value_without_an_unescaped_wildcard_stays_literal() {
        assert!(matcher("plain").matches("plain", MatchMode::Equals));
        assert!(matcher("\\*").matches("\\*", MatchMode::Equals));
    }

    #[test]
    fn literal_equals_uses_java_style_simple_case_mapping() {
        assert!(matcher("i").matches("İ", MatchMode::Equals));
        assert!(matcher("ß").matches("ẞ", MatchMode::Equals));
        assert!(!matcher("FF").matches("ﬀ", MatchMode::Equals));
    }
}
