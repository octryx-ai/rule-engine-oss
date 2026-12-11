use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ListMembership;
use crate::errors::{BuildError, BuildErrorKind};
use crate::wildcard::{
    MatchMode, Pattern, Token, contains_wildcard, equals_ignore_case, is_dot_character,
    simple_case_fold_key,
};

/// How entries in a compiled reference list are matched against a transaction value.
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum ListMatchMode {
    /// Exact string equality. Wildcard characters (`*`, `?`, `#`) are treated as literals.
    #[default]
    Exact,
    /// Case-insensitive literal equality using the engine's Java-compatible simple case mapping.
    /// Wildcard characters (`*`, `?`, `#`) are treated as literals.
    ExactIgnoreCase,
    /// Case-insensitive literal matching for plain entries plus wildcard matching (`*`, `?`, `#`,
    /// backslash escaping) with the exact semantics of `EQUALS_TEXT`.
    Wildcard,
}

/// Bounds enforced when compiling an immutable reference list generation.
///
/// Custom limits may only tighten the defaults; widening any bound fails closed.
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ListLimits {
    pub max_entries: usize,
    pub max_wildcard_patterns: usize,
    pub max_entry_bytes: usize,
    pub max_total_bytes: usize,
}

impl Default for ListLimits {
    fn default() -> Self {
        Self {
            max_entries: 50_000,
            max_wildcard_patterns: 2_048,
            max_entry_bytes: 4_096,
            max_total_bytes: 32 * 1024 * 1024,
        }
    }
}

/// A compiled, immutable, bounded reference list ready for hot-path evaluation.
#[derive(Clone, Debug)]
pub struct CompiledList {
    mode: ListMatchMode,
    entry_count: usize,
    wildcard_count: usize,
    storage: ListStorage,
}

#[derive(Clone, Debug)]
enum ListStorage {
    Exact(HashSet<String>),
    ExactIgnoreCase(HashMap<String, Vec<String>>),
    Wildcard {
        exact: HashMap<String, Vec<String>>,
        patterns: Vec<CompiledPatternEntry>,
    },
}

#[derive(Clone, Debug)]
struct CompiledPatternEntry {
    original: String,
    matcher: PatternFastPath,
}

#[derive(Clone, Debug)]
enum PatternFastPath {
    AnyNonLineTerminator,
    Prefix {
        prefix_lower: String,
    },
    Suffix {
        suffix_lower: String,
    },
    Contains {
        needle_lower: String,
        fallback: Pattern,
    },
    General(Pattern),
}

impl CompiledList {
    /// Compiles a bounded list according to `mode` and `limits`.
    ///
    /// # Errors
    ///
    /// Returns [`BuildError`] if `limits` are invalid or widen the v1 maxima, any entry or
    /// aggregate size exceeds `limits`, the wildcard pattern count exceeds
    /// `limits.max_wildcard_patterns`, or a wildcard entry contains an invalid escape sequence.
    pub fn compile<I, S>(
        mode: ListMatchMode,
        entries: I,
        limits: ListLimits,
    ) -> Result<Self, BuildError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        validate_list_limits(&limits)?;
        let mut entry_count = 0usize;
        let mut wildcard_count = 0usize;
        let mut total_bytes = 0usize;

        let mut exact_set = HashSet::new();
        let mut fold_map = HashMap::<String, Vec<String>>::new();
        let mut patterns = Vec::<CompiledPatternEntry>::new();

        for (index, raw) in entries.into_iter().enumerate() {
            let entry = raw.into();
            entry_count += 1;
            if entry_count > limits.max_entries {
                return Err(bound("entries", entry_count, limits.max_entries));
            }
            if entry.len() > limits.max_entry_bytes {
                return Err(bound(
                    &format!("entries[{index}]"),
                    entry.len(),
                    limits.max_entry_bytes,
                ));
            }
            total_bytes = total_bytes.saturating_add(entry.len());
            if total_bytes > limits.max_total_bytes {
                return Err(bound(
                    &format!("entries[{index}]"),
                    total_bytes,
                    limits.max_total_bytes,
                ));
            }

            match mode {
                ListMatchMode::Exact => {
                    exact_set.insert(entry);
                }
                ListMatchMode::ExactIgnoreCase => {
                    insert_ignore_case(&mut fold_map, entry);
                }
                ListMatchMode::Wildcard => {
                    if contains_wildcard(&entry) {
                        wildcard_count += 1;
                        if wildcard_count > limits.max_wildcard_patterns {
                            return Err(bound(
                                &format!("entries[{index}]"),
                                wildcard_count,
                                limits.max_wildcard_patterns,
                            ));
                        }
                        let pattern = Pattern::compile(&entry).map_err(|message| {
                            BuildError::new(
                                BuildErrorKind::InvalidWildcard,
                                format!("entries[{index}]"),
                                message,
                            )
                        })?;
                        let matcher = classify_pattern(pattern);
                        patterns.push(CompiledPatternEntry {
                            original: entry,
                            matcher,
                        });
                    } else {
                        insert_ignore_case(&mut fold_map, entry);
                    }
                }
            }
        }

        let storage = match mode {
            ListMatchMode::Exact => ListStorage::Exact(exact_set),
            ListMatchMode::ExactIgnoreCase => ListStorage::ExactIgnoreCase(fold_map),
            ListMatchMode::Wildcard => ListStorage::Wildcard {
                exact: fold_map,
                patterns,
            },
        };

        Ok(Self {
            mode,
            entry_count,
            wildcard_count,
            storage,
        })
    }

    #[must_use]
    pub const fn mode(&self) -> ListMatchMode {
        self.mode
    }

    #[must_use]
    pub const fn entry_count(&self) -> usize {
        self.entry_count
    }

    #[must_use]
    pub const fn wildcard_count(&self) -> usize {
        self.wildcard_count
    }

    /// Reports whether `value` matches any entry in this list.
    #[must_use]
    pub fn contains(&self, value: &str) -> bool {
        self.first_match(value).is_some()
    }

    /// Returns the first entry or wildcard pattern in this list that matches `value`.
    ///
    /// In [`ListMatchMode::Wildcard`], exact literal entries are checked first in `O(1)` time,
    /// followed by wildcard patterns in their compiled insertion order.
    #[must_use]
    pub fn first_match(&self, value: &str) -> Option<&str> {
        match &self.storage {
            ListStorage::Exact(values) => values.get(value).map(String::as_str),
            ListStorage::ExactIgnoreCase(buckets) => lookup_ignore_case(buckets, value),
            ListStorage::Wildcard { exact, patterns } => {
                if let Some(matched) = lookup_ignore_case(exact, value) {
                    return Some(matched);
                }
                if patterns.is_empty() {
                    return None;
                }
                let actual_lower = value.to_lowercase();
                let no_line_breaks = all_dot_characters(&actual_lower);
                patterns
                    .iter()
                    .find(|entry| entry.matcher.matches(&actual_lower, no_line_breaks))
                    .map(|entry| entry.original.as_str())
            }
        }
    }
}

/// An immutable local collection of compiled lists that implements [`ListMembership`].
#[derive(Clone, Debug, Default)]
pub struct CompiledLists {
    lists: BTreeMap<u64, CompiledList>,
}

impl CompiledLists {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            lists: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, list_id: u64, list: CompiledList) -> Option<CompiledList> {
        self.lists.insert(list_id, list)
    }

    #[must_use]
    pub fn get(&self, list_id: u64) -> Option<&CompiledList> {
        self.lists.get(&list_id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.lists.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lists.is_empty()
    }

    /// Returns the first matching entry or wildcard pattern in `list_id`, if present.
    #[must_use]
    pub fn first_match(&self, list_id: u64, value: &str) -> Option<&str> {
        self.lists
            .get(&list_id)
            .and_then(|list| list.first_match(value))
    }
}

impl ListMembership for CompiledLists {
    fn has_list(&self, list_id: u64) -> bool {
        self.lists.contains_key(&list_id)
    }

    fn contains(&self, list_id: u64, value: &str) -> bool {
        self.lists
            .get(&list_id)
            .is_some_and(|list| list.contains(value))
    }
}

impl PatternFastPath {
    fn matches(&self, actual_lower: &str, no_line_breaks: bool) -> bool {
        match self {
            Self::AnyNonLineTerminator => no_line_breaks,
            Self::Prefix { prefix_lower } => actual_lower
                .strip_prefix(prefix_lower.as_str())
                .is_some_and(|rest| no_line_breaks || all_dot_characters(rest)),
            Self::Suffix { suffix_lower } => actual_lower
                .strip_suffix(suffix_lower.as_str())
                .is_some_and(|rest| no_line_breaks || all_dot_characters(rest)),
            Self::Contains {
                needle_lower,
                fallback,
            } => {
                if no_line_breaks {
                    actual_lower.contains(needle_lower.as_str())
                } else {
                    fallback.matches(actual_lower, MatchMode::Equals)
                }
            }
            Self::General(pattern) => pattern.matches(actual_lower, MatchMode::Equals),
        }
    }
}

fn classify_pattern(pattern: Pattern) -> PatternFastPath {
    let tokens = pattern.tokens();
    if matches!(tokens, [Token::AnySequence]) {
        return PatternFastPath::AnyNonLineTerminator;
    }
    if let [prefix @ .., Token::AnySequence] = tokens
        && let Some(prefix_lower) = collect_literals(prefix)
    {
        return PatternFastPath::Prefix { prefix_lower };
    }
    if let [Token::AnySequence, suffix @ ..] = tokens
        && let Some(suffix_lower) = collect_literals(suffix)
    {
        return PatternFastPath::Suffix { suffix_lower };
    }
    if let [Token::AnySequence, middle @ .., Token::AnySequence] = tokens
        && let Some(needle_lower) = collect_literals(middle)
    {
        return PatternFastPath::Contains {
            needle_lower,
            fallback: pattern,
        };
    }
    PatternFastPath::General(pattern)
}

fn collect_literals(tokens: &[Token]) -> Option<String> {
    let mut out = String::with_capacity(tokens.len());
    for token in tokens {
        match token {
            Token::Literal(character) => out.push(*character),
            Token::AnySequence | Token::AnyCharacter | Token::Digit => return None,
        }
    }
    Some(out)
}

fn insert_ignore_case(buckets: &mut HashMap<String, Vec<String>>, entry: String) {
    let key = simple_case_fold_key(&entry);
    let bucket = buckets.entry(key).or_default();
    if !bucket
        .iter()
        .any(|existing| equals_ignore_case(existing, &entry))
    {
        bucket.push(entry);
    }
}

fn lookup_ignore_case<'a>(
    buckets: &'a HashMap<String, Vec<String>>,
    value: &str,
) -> Option<&'a str> {
    let key = simple_case_fold_key(value);
    buckets.get(&key).and_then(|bucket| {
        bucket
            .iter()
            .find(|candidate| equals_ignore_case(value, candidate))
            .map(String::as_str)
    })
}

fn all_dot_characters(value: &str) -> bool {
    value.chars().all(is_dot_character)
}

fn validate_list_limits(limits: &ListLimits) -> Result<(), BuildError> {
    let maxima = ListLimits::default();
    let bounded = [
        ("max_entries", limits.max_entries, maxima.max_entries),
        (
            "max_wildcard_patterns",
            limits.max_wildcard_patterns,
            maxima.max_wildcard_patterns,
        ),
        (
            "max_entry_bytes",
            limits.max_entry_bytes,
            maxima.max_entry_bytes,
        ),
        (
            "max_total_bytes",
            limits.max_total_bytes,
            maxima.max_total_bytes,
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
    Ok(())
}

fn bound(path: &str, actual: usize, limit: usize) -> BuildError {
    BuildError::new(
        BuildErrorKind::BoundExceeded,
        path,
        format!("size {actual} exceeds limit {limit}"),
    )
}
