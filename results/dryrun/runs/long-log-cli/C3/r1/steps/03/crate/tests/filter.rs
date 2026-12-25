//! Tests for `Filter` and filtered summaries.

use logsum::{Filter, Level, Summary, parse_line};

fn matches(filter: &Filter, line: &str) -> bool {
    filter.matches(&parse_line(line).unwrap())
}

#[test]
fn empty_filter_accepts_everything() {
    let filter = Filter::new();
    for level in Level::ALL {
        assert!(matches(&filter, &format!("ts {level} any.target: m")));
    }
}

#[test]
fn min_level_is_inclusive() {
    let filter = Filter::new().min_level(Level::Warn);
    assert!(!matches(&filter, "ts TRACE t: m"));
    assert!(!matches(&filter, "ts INFO t: m"));
    assert!(matches(&filter, "ts WARN t: m"));
    assert!(matches(&filter, "ts ERROR t: m"));
}

#[test]
fn target_prefix_is_plain_case_sensitive_prefix() {
    let filter = Filter::new().target_prefix("http");
    assert!(matches(&filter, "ts INFO http: m"));
    assert!(matches(&filter, "ts INFO http.server: m"));
    assert!(matches(&filter, "ts INFO httpd: m"));
    assert!(!matches(&filter, "ts INFO HTTP.server: m"));
    assert!(!matches(&filter, "ts INFO app.http: m"));
}

#[test]
fn criteria_are_combined_with_and() {
    let filter = Filter::new().min_level(Level::Error).target_prefix("db");
    assert!(matches(&filter, "ts ERROR db: m"));
    assert!(!matches(&filter, "ts WARN db: m"));
    assert!(!matches(&filter, "ts ERROR http: m"));
}

#[test]
fn filtered_summary_skips_records_but_counts_malformed() {
    let mut summary = Summary::with_filter(Filter::new().target_prefix("http."));
    summary.add_text(
        "ts INFO http.server: a\nts ERROR db: b\ngarbage\nts warn http.server: lowercase\n",
    );
    assert_eq!(summary.records(), 1);
    assert_eq!(summary.malformed(), 2);
    assert_eq!(summary.target_count("db"), 0);
    let targets: Vec<_> = summary.targets().collect();
    assert_eq!(targets, [("http.server", 1)]);
}
