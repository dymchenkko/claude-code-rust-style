//! Tests for `Summary`.

use logsum::{Filter, Level, Summary};

const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z WARN http.server: slow request
2026-11-21T10:00:02Z ERROR db: connection lost
not a log line
2026-11-21T10:00:03Z INFO db: reconnected
2026-11-21T10:00:04Z info db: lowercase level is malformed
";

#[test]
fn empty_summary_has_no_counts() {
    let summary = Summary::new();
    assert_eq!(summary, Summary::from_text(""));
    assert_eq!(summary.records(), 0);
    assert_eq!(summary.malformed(), 0);
    assert_eq!(summary.targets().count(), 0);
    assert!(summary.levels().all(|(_, count)| count == 0));
}

#[test]
fn counts_levels_targets_and_malformed() {
    let summary = Summary::from_text(SAMPLE);
    assert_eq!(
        summary.levels().collect::<Vec<_>>(),
        [
            (Level::Trace, 0),
            (Level::Debug, 0),
            (Level::Info, 2),
            (Level::Warn, 1),
            (Level::Error, 1),
        ]
    );
    assert_eq!(summary.records(), 4);
    assert_eq!(summary.malformed(), 2);
    assert_eq!(
        summary.targets().collect::<Vec<_>>(),
        [("db", 2), ("http.server", 2)]
    );
}

#[test]
fn malformed_lines_do_not_count_towards_targets() {
    let summary = Summary::from_text("t info db: m\nt INFO db:\n");
    assert_eq!(summary.malformed(), 2);
    assert_eq!(summary.target_count("db"), 0);
}

#[test]
fn unknown_target_counts_zero() {
    assert_eq!(Summary::from_text(SAMPLE).target_count("nope"), 0);
}

#[test]
fn blank_lines_are_ignored() {
    let summary = Summary::from_text("\n   \n\t\nt INFO app: m\n\n \r\n");
    assert_eq!(summary.records(), 1);
    assert_eq!(summary.malformed(), 0);
}

#[test]
fn accepts_crlf_and_missing_final_newline() {
    let summary = Summary::from_text("t INFO app: a\r\nt WARN app: b");
    assert_eq!(summary.records(), 2);
    assert_eq!(summary.malformed(), 0);
    assert_eq!(summary.target_count("app"), 2);
}

#[test]
fn add_line_matches_add_text() {
    let mut by_line = Summary::new();
    for line in SAMPLE.lines() {
        by_line.add_line(line);
    }
    assert_eq!(by_line, Summary::from_text(SAMPLE));
}

#[test]
fn merge_equals_summary_of_concatenation() {
    let other = "t DEBUG cache: miss\nbroken\nt ERROR db: timeout\n\n";
    let mut merged = Summary::from_text(SAMPLE);
    merged.merge(Summary::from_text(other));

    assert_eq!(merged, Summary::from_text(&format!("{SAMPLE}{other}")));
    assert_eq!(merged.malformed(), 3);
    assert_eq!(merged.target_count("db"), 3);
    assert_eq!(merged.target_count("cache"), 1);
}

#[test]
fn merge_is_order_independent() {
    let a = Summary::from_text(SAMPLE);
    let b = Summary::from_text("t TRACE x: 1\nt TRACE db: 2\n");

    let mut ab = a.clone();
    ab.merge(b.clone());
    let mut ba = b;
    ba.merge(a);
    assert_eq!(ab, ba);
}

#[test]
fn merging_empty_is_identity() {
    let mut summary = Summary::from_text(SAMPLE);
    summary.merge(Summary::new());
    assert_eq!(summary, Summary::from_text(SAMPLE));

    let mut empty = Summary::new();
    empty.merge(Summary::from_text(SAMPLE));
    assert_eq!(empty, Summary::from_text(SAMPLE));
}

#[test]
fn filter_applies_to_records_but_not_malformed() {
    let filter = Filter::new().min_level(Level::Warn).target_prefix("db");
    let mut summary = Summary::with_filter(filter);
    summary.add_text(SAMPLE);
    assert_eq!(summary.records(), 1);
    assert_eq!(summary.count(Level::Error), 1);
    assert_eq!(summary.malformed(), 2);
    assert_eq!(summary.targets().collect::<Vec<_>>(), [("db", 1)]);
}

#[test]
fn add_reader_matches_add_text() {
    let text = "t INFO a: 1\r\nt WARN b: 2\n\nbroken\r\nt ERROR a: 3";
    let mut from_reader = Summary::new();
    from_reader.add_reader(text.as_bytes()).unwrap();
    assert_eq!(from_reader, Summary::from_text(text));
}

#[test]
fn add_reader_replaces_invalid_utf8() {
    let mut summary = Summary::new();
    summary
        .add_reader(&b"t INFO app: bad \xff byte\n\xff\n"[..])
        .unwrap();
    assert_eq!(summary.records(), 1);
    assert_eq!(summary.malformed(), 1);
}

#[test]
fn level_parses_case_insensitively() {
    for (text, level) in [
        ("trace", Level::Trace),
        ("Debug", Level::Debug),
        ("ERROR", Level::Error),
    ] {
        assert_eq!(text.parse::<Level>().unwrap(), level);
    }
    for level in Level::ALL {
        assert_eq!(level.to_string().parse::<Level>().unwrap(), level);
    }
    let err = "WARNING".parse::<Level>().unwrap_err();
    assert!(err.to_string().contains("unknown level `WARNING`"), "{err}");
}
