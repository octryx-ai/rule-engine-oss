use std::collections::BTreeMap;

use canonical_rule_engine::{
    Action, BuildErrorKind, CompiledList, CompiledLists, Condition, ConditionExpression,
    ConditionValue, Engine, Limits, ListLimits, ListMatchMode, Operator, Rule, RuleSet,
    SCHEMA_VERSION,
};

fn list_rule_set(operator: Operator, list_id: u64) -> RuleSet {
    RuleSet {
        schema_version: SCHEMA_VERSION,
        rules: vec![Rule {
            name: Some("pattern-list-rule".to_owned()),
            number: Some(1),
            active: true,
            shadow_only: false,
            conditions: vec![Condition {
                variable: "MERCHANT".to_owned(),
                matches_when_absent: false,
                expression: ConditionExpression::Compare {
                    operator,
                    value: ConditionValue::ListRef { list_id },
                },
            }],
            actions: vec![Action {
                variable: "DECISION".to_owned(),
                value: Some("decline".to_owned()),
            }],
            scores: Vec::new(),
        }],
        score_bounds: BTreeMap::new(),
    }
}

#[test]
fn exact_mode_is_case_sensitive_and_treats_wildcards_as_literals() {
    let list = CompiledList::compile(
        ListMatchMode::Exact,
        ["Acme*", "plain", "example corp., ltd."],
        ListLimits::default(),
    )
    .expect("exact list must compile");

    assert_eq!(list.mode(), ListMatchMode::Exact);
    assert_eq!(list.entry_count(), 3);
    assert_eq!(list.wildcard_count(), 0);
    assert_eq!(list.first_match("Acme*"), Some("Acme*"));
    assert_eq!(list.first_match("Acme Corp"), None);
    assert_eq!(list.first_match("PLAIN"), None);
    assert_eq!(
        list.first_match("example corp., ltd."),
        Some("example corp., ltd.")
    );
}

#[test]
fn exact_ignore_case_matches_java_simple_case_mapping_without_wildcards() {
    let list = CompiledList::compile(
        ListMatchMode::ExactIgnoreCase,
        ["i", "ß", "FF", "prefix*"],
        ListLimits::default(),
    )
    .expect("case-insensitive list must compile");

    assert_eq!(list.wildcard_count(), 0);
    assert_eq!(list.first_match("İ"), Some("i"));
    assert_eq!(list.first_match("ẞ"), Some("ß"));
    assert_eq!(list.first_match("ﬀ"), None);
    assert_eq!(list.first_match("PREFIX*"), Some("prefix*"));
    assert_eq!(list.first_match("prefix value"), None);
}

#[test]
fn wildcard_mode_handles_all_pattern_shapes_and_explains_matches() {
    let list = CompiledList::compile(
        ListMatchMode::Wildcard,
        [
            "example corp., ltd.",
            "northstar*",
            "*@example.test",
            "*sample phrase*",
            "alpha*omega",
            "tüm örnek metın*",
            "52##",
            "a?c",
            "tag*\\#",
            "\\*",
        ],
        ListLimits::default(),
    )
    .expect("wildcard list must compile");

    assert_eq!(list.entry_count(), 10);
    assert_eq!(list.wildcard_count(), 8);

    // Exact literal entries hit the O(1) exact partition first.
    assert_eq!(
        list.first_match("EXAMPLE CORP., LTD."),
        Some("example corp., ltd.")
    );
    assert_eq!(list.first_match("\\*"), Some("\\*"));

    // Prefix, suffix, contains, general, unicode, digit, single-char and escaped wildcards.
    assert_eq!(list.first_match("Northstar Market"), Some("northstar*"));
    assert_eq!(
        list.first_match("USER123@EXAMPLE.TEST"),
        Some("*@example.test")
    );
    assert_eq!(
        list.first_match("PAY * SAMPLE PHRASE LTD"),
        Some("*sample phrase*")
    );
    assert_eq!(list.first_match("ALPHA.MIDDLE.OMEGA"), Some("alpha*omega"));
    assert_eq!(
        list.first_match("TÜM ÖRNEK METİN 123"),
        None,
        "Turkish dotted capital İ lowers to 'i' + combining dot, matching Rust default lowercase"
    );
    assert_eq!(
        list.first_match("TÜM ÖRNEK METıN 123"),
        Some("tüm örnek metın*")
    );
    assert_eq!(list.first_match("5299"), Some("52##"));
    assert_eq!(list.first_match("52ab"), None);
    assert_eq!(list.first_match("A😀C"), Some("a?c"));
    assert_eq!(list.first_match("tag-value#"), Some("tag*\\#"));
    assert_eq!(list.first_match("tag-value9"), None);
}

#[test]
fn wildcard_fast_paths_respect_line_terminators() {
    let list = CompiledList::compile(
        ListMatchMode::Wildcard,
        ["foo*", "*bar", "*mid*"],
        ListLimits::default(),
    )
    .expect("wildcard list must compile");

    assert!(!list.contains("foo\nbar"));
    assert!(!list.contains("pre\rbar"));
    assert!(!list.contains("x\u{2028}midy"));
    assert!(list.contains("foo_ok"));
    assert!(list.contains("ok_bar"));
    assert!(list.contains("xxmidyy"));

    let star = CompiledList::compile(ListMatchMode::Wildcard, ["*"], ListLimits::default())
        .expect("star pattern must compile");
    assert!(star.contains("anything without newline"));
    assert!(!star.contains("line1\nline2"));
}

#[test]
fn large_mixed_wildcard_list_evaluates_through_engine_list_ref() {
    let mut entries = Vec::with_capacity(836);
    for index in 0..671 {
        entries.push(format!("exact entry {index:04}"));
    }
    for index in 0..164 {
        entries.push(format!("pattern-prefix-{index:03}*"));
    }
    entries.push("account-*@example.test".to_owned());

    let compiled = CompiledList::compile(ListMatchMode::Wildcard, entries, ListLimits::default())
        .expect("836-entry wildcard list must compile");
    assert_eq!(compiled.entry_count(), 836);
    assert_eq!(compiled.wildcard_count(), 165);

    let mut lists = CompiledLists::new();
    lists.insert(7001, compiled);

    let engine = Engine::new(
        list_rule_set(Operator::ElementOfList, 7001),
        Limits::default(),
    )
    .expect("list-ref engine must compile");

    let hit_exact = engine
        .transaction(vec![(
            "MERCHANT".to_owned(),
            Some("EXACT ENTRY 0420".to_owned()),
        )])
        .expect("transaction must compile");
    let exact_outcome = engine
        .evaluate(&hit_exact, &lists)
        .expect("evaluation must succeed");
    assert_eq!(
        exact_outcome.fired,
        vec![Some("pattern-list-rule".to_owned())]
    );
    assert_eq!(exact_outcome.output("DECISION"), Some("decline"));

    let hit_wildcard = engine
        .transaction(vec![(
            "MERCHANT".to_owned(),
            Some("ACCOUNT-99@EXAMPLE.TEST".to_owned()),
        )])
        .expect("transaction must compile");
    let wildcard_outcome = engine
        .evaluate(&hit_wildcard, &lists)
        .expect("evaluation must succeed");
    assert_eq!(
        wildcard_outcome.fired,
        vec![Some("pattern-list-rule".to_owned())]
    );
    assert_eq!(wildcard_outcome.output("DECISION"), Some("decline"));
    assert_eq!(
        lists.first_match(7001, "ACCOUNT-99@EXAMPLE.TEST"),
        Some("account-*@example.test")
    );

    let miss = engine
        .transaction(vec![(
            "MERCHANT".to_owned(),
            Some("Benign Store".to_owned()),
        )])
        .expect("transaction must compile");
    let miss_outcome = engine
        .evaluate(&miss, &lists)
        .expect("evaluation must succeed");
    assert!(miss_outcome.fired.is_empty());
    assert_eq!(miss_outcome.output("DECISION"), None);
}

#[test]
fn wildcard_list_rejects_invalid_escapes_and_enforces_bounds() {
    let bad_escape = CompiledList::compile(
        ListMatchMode::Wildcard,
        ["ok*", "bad*\\d"],
        ListLimits::default(),
    )
    .expect_err("invalid escape must fail closed");
    assert_eq!(bad_escape.kind(), BuildErrorKind::InvalidWildcard);
    assert_eq!(bad_escape.path(), "entries[1]");

    let tight = ListLimits {
        max_entries: 4,
        max_wildcard_patterns: 2,
        max_entry_bytes: 16,
        max_total_bytes: 64,
    };
    let too_many_wildcards =
        CompiledList::compile(ListMatchMode::Wildcard, ["a*", "b*", "c*"], tight)
            .expect_err("wildcard bound must fail closed");
    assert_eq!(too_many_wildcards.kind(), BuildErrorKind::BoundExceeded);

    let too_many_entries =
        CompiledList::compile(ListMatchMode::Exact, ["1", "2", "3", "4", "5"], tight)
            .expect_err("entry bound must fail closed");
    assert_eq!(too_many_entries.kind(), BuildErrorKind::BoundExceeded);

    let entry_too_long = CompiledList::compile(ListMatchMode::Exact, ["12345678901234567"], tight)
        .expect_err("entry byte bound must fail closed");
    assert_eq!(entry_too_long.kind(), BuildErrorKind::BoundExceeded);

    let widened = ListLimits {
        max_wildcard_patterns: ListLimits::default().max_wildcard_patterns + 1,
        ..ListLimits::default()
    };
    let widened_err = CompiledList::compile(ListMatchMode::Wildcard, ["a*"], widened)
        .expect_err("widening v1 list limits must fail closed");
    assert_eq!(widened_err.kind(), BuildErrorKind::InvalidRule);
}
