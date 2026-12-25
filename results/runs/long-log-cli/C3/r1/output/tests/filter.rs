//! Tests for `Filter`, `Summary::with_filter` and `Summary::add_reader`.

use logsum::{Filter, Level, Summary, parse_line};

const SAMPLE: &str = "\
t INFO http.server: served
t WARN db::pool: nearly exhausted
t ERROR db::pool: lost
t DEBUG dbx: not db
t TRACE db: very chatty
not a record
";

fn matches(filter: &Filter, line: &str) -> bool {
    filter.matches(&parse_line(line).unwrap())
}

#[test]
fn default_filter_matches_everything() {
    let filter = Filter::new();
    for level in Level::ALL {
        assert!(matches(&filter, &format!("t {level} any: x")));
    }
}

#[test]
fn min_level_is_inclusive() {
    let filter = Filter::new().min_level(Level::Warn);
    assert!(!matches(&filter, "t INFO a: x"));
    assert!(matches(&filter, "t WARN a: x"));
    assert!(matches(&filter, "t ERROR a: x"));
}

#[test]
fn target_prefix_is_a_plain_string_prefix() {
    let filter = Filter::new().target_prefix("db");
    assert!(matches(&filter, "t INFO db: x"));
    assert!(matches(&filter, "t INFO db::pool: x"));
    assert!(matches(&filter, "t INFO dbx: x"));
    assert!(!matches(&filter, "t INFO http.db: x"));
    assert!(!matches(&filter, "t INFO DB: x"));
}

#[test]
fn empty_target_prefix_matches_everything() {
    assert!(matches(&Filter::new().target_prefix(""), "t INFO a: x"));
}

#[test]
fn both_conditions_must_hold() {
    let filter = Filter::new().min_level(Level::Warn).target_prefix("db::");
    assert!(matches(&filter, "t ERROR db::pool: x"));
    assert!(!matches(&filter, "t INFO db::pool: x"));
    assert!(!matches(&filter, "t ERROR http: x"));
}

#[test]
fn filtered_summary_counts_only_matching_records() {
    let mut s = Summary::with_filter(Filter::new().min_level(Level::Warn).target_prefix("db"));
    s.add_text(SAMPLE);
    assert_eq!(s.records(), 2);
    assert_eq!(s.count(Level::Warn), 1);
    assert_eq!(s.count(Level::Error), 1);
    assert_eq!(s.targets().collect::<Vec<_>>(), [("db::pool", 2)]);
}

#[test]
fn filters_never_hide_malformed_lines() {
    let mut s = Summary::with_filter(Filter::new().min_level(Level::Error).target_prefix("zzz"));
    s.add_text(SAMPLE);
    assert_eq!(s.records(), 0);
    assert_eq!(s.malformed(), 1);
}

#[test]
fn reader_matches_text() {
    for text in [SAMPLE, "t INFO a: x\r\n\r\nbad\r\nt WARN b: y", ""] {
        let mut from_reader = Summary::new();
        from_reader.add_reader(text.as_bytes()).unwrap();
        assert_eq!(from_reader, Summary::from_text(text), "input {text:?}");
    }
}

#[test]
fn reader_tolerates_invalid_utf8() {
    let input: &[u8] = b"t INFO a: caf\xe9\nt WARN \xff: x\n\xfe\xfe\n";
    let mut s = Summary::new();
    s.add_reader(input).unwrap();
    assert_eq!(s.count(Level::Info), 1);
    assert_eq!(s.target_count("a"), 1);
    // The invalid target is replaced, not rejected.
    assert_eq!(s.count(Level::Warn), 1);
    assert_eq!(s.malformed(), 1);
}
