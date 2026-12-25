//! Tests for `Filter`, `Level::from_str` and filtered summaries.

use logsum::{Filter, Level, Summary, parse_line};

const LOG: &str = "\
t TRACE http.server: a
t DEBUG http.server: b
t INFO db.pool: c
t WARN db.pool: d
t ERROR db.replica: e
t ERROR http.server: f
not a log line
t FATAL db.pool: unknown level
";

fn summarize(filter: Filter) -> Summary {
    let mut summary = Summary::with_filter(filter);
    summary.add_text(LOG);
    summary
}

#[test]
fn level_from_str_accepts_any_case() {
    for level in Level::ALL {
        let upper = level.to_string();
        assert_eq!(upper.parse::<Level>().unwrap(), level);
        assert_eq!(upper.to_lowercase().parse::<Level>().unwrap(), level);
    }
}

#[test]
fn level_from_str_rejects_unknown_names() {
    for input in ["", "fatal", "warning", " warn"] {
        let err = input.parse::<Level>().unwrap_err();
        assert_eq!(err.input(), input);
    }
}

#[test]
fn default_filter_matches_everything() {
    assert_eq!(summarize(Filter::new()), {
        let mut s = Summary::new();
        s.add_text(LOG);
        s
    });
    assert_eq!(summarize(Filter::new()).records(), 6);
}

#[test]
fn min_level_counts_that_level_and_above() {
    let summary = summarize(Filter::new().with_min_level(Level::Warn));
    assert_eq!(summary.records(), 3);
    assert_eq!(summary.count(Level::Info), 0);
    assert_eq!(summary.count(Level::Warn), 1);
    assert_eq!(summary.count(Level::Error), 2);
}

#[test]
fn target_prefix_is_a_plain_prefix() {
    let summary = summarize(Filter::new().with_target_prefix("db."));
    assert_eq!(summary.records(), 3);
    let targets: Vec<_> = summary.targets().collect();
    assert_eq!(targets, [("db.pool", 2), ("db.replica", 1)]);

    // Not a path-segment match: `db.p` also matches `db.pool`.
    assert_eq!(
        summarize(Filter::new().with_target_prefix("db.p")).records(),
        2
    );
    // Case-sensitive.
    assert_eq!(
        summarize(Filter::new().with_target_prefix("DB")).records(),
        0
    );
}

#[test]
fn filters_combine() {
    let filter = Filter::new()
        .with_min_level(Level::Error)
        .with_target_prefix("http");
    let summary = summarize(filter);
    assert_eq!(summary.records(), 1);
    assert_eq!(summary.target_count("http.server"), 1);
}

#[test]
fn malformed_lines_are_counted_whatever_the_filter() {
    let strict = Filter::new()
        .with_min_level(Level::Error)
        .with_target_prefix("nothing-matches");
    let summary = summarize(strict);
    assert_eq!(summary.records(), 0);
    assert_eq!(summary.malformed(), 2);
}

#[test]
fn filter_matches_agrees_with_summary() {
    let filter = Filter::new().with_min_level(Level::Info);
    let expected = LOG
        .lines()
        .filter_map(|line| parse_line(line).ok())
        .filter(|record| filter.matches(record))
        .count();
    assert_eq!(
        summarize(filter).records(),
        u64::try_from(expected).unwrap()
    );
}

#[test]
fn add_reader_matches_add_text() {
    let mut from_reader = Summary::new();
    from_reader.add_reader(LOG.as_bytes()).unwrap();
    let mut from_text = Summary::new();
    from_text.add_text(LOG);
    assert_eq!(from_reader, from_text);
}

#[test]
fn add_reader_tolerates_invalid_utf8() {
    let mut summary = Summary::new();
    summary
        .add_reader(&b"t INFO app: caf\xe9\r\n\xff\xfe\nt WARN app: ok"[..])
        .unwrap();
    assert_eq!(summary.count(Level::Info), 1);
    assert_eq!(summary.count(Level::Warn), 1);
    assert_eq!(summary.malformed(), 1);
}
