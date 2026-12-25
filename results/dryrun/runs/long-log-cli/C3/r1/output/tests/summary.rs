//! Tests for `Summary`.

use logsum::{Level, Summary};

const LOG_A: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z WARN http.server: slow request
garbage
2026-11-21T10:00:02Z ERROR db: connection lost
2026-11-21T10:00:03Z info db: lowercase level is malformed
";

const LOG_B: &str = "\
2026-11-21T11:00:00Z DEBUG db: reconnecting
2026-11-21T11:00:01Z INFO db: reconnected

2026-11-21T11:00:02Z TRACE my_app::cache: hit
another bad line
";

fn summarize(text: &str) -> Summary {
    let mut summary = Summary::new();
    summary.add_text(text);
    summary
}

#[test]
fn empty_summary_has_no_counts() {
    let summary = Summary::new();
    assert_eq!(summary.records(), 0);
    assert_eq!(summary.malformed(), 0);
    assert!(summary.levels().all(|(_, count)| count == 0));
    assert_eq!(summary.targets().count(), 0);
    assert_eq!(summary, summarize(""));
}

#[test]
fn counts_levels_targets_and_malformed_lines() {
    let summary = summarize(LOG_A);

    assert_eq!(summary.level_count(Level::Trace), 0);
    assert_eq!(summary.level_count(Level::Debug), 0);
    assert_eq!(summary.level_count(Level::Info), 1);
    assert_eq!(summary.level_count(Level::Warn), 1);
    assert_eq!(summary.level_count(Level::Error), 1);
    assert_eq!(summary.records(), 3);
    assert_eq!(summary.malformed(), 2);

    assert_eq!(summary.target_count("http.server"), 2);
    assert_eq!(summary.target_count("db"), 1);
    assert_eq!(summary.target_count("unknown"), 0);
}

#[test]
fn each_level_is_counted_separately() {
    let mut summary = Summary::new();
    for (i, level) in Level::ALL.into_iter().enumerate() {
        // Level at position `i` appears `i + 1` times.
        for _ in 0..=i {
            summary.add_line(&format!("ts {level} t: m"));
        }
    }
    for (i, level) in Level::ALL.into_iter().enumerate() {
        assert_eq!(summary.level_count(level), i as u64 + 1, "level {level}");
    }
}

#[test]
fn levels_lists_every_level_in_severity_order() {
    let summary = summarize(LOG_A);
    let levels: Vec<_> = summary.levels().collect();
    assert_eq!(
        levels,
        [
            (Level::Trace, 0),
            (Level::Debug, 0),
            (Level::Info, 1),
            (Level::Warn, 1),
            (Level::Error, 1),
        ]
    );
}

#[test]
fn targets_are_sorted_by_name() {
    let summary = summarize(LOG_B);
    let targets: Vec<_> = summary.targets().collect();
    assert_eq!(targets, [("db", 2), ("my_app::cache", 1)]);
}

#[test]
fn malformed_lines_do_not_count_towards_targets() {
    let summary = summarize("ts NOTICE db: hello\nts INFO db hello\n");
    assert_eq!(summary.malformed(), 2);
    assert_eq!(summary.targets().count(), 0);
}

#[test]
fn blank_lines_are_ignored() {
    let summary = summarize("\n\n   \n\t\nts INFO t: m\n\r\n");
    assert_eq!(summary.records(), 1);
    assert_eq!(summary.malformed(), 0);
}

#[test]
fn accepts_crlf_line_endings() {
    let summary = summarize("ts INFO a: m\r\nts WARN b: m\r\n");
    assert_eq!(summary.records(), 2);
    assert_eq!(summary.malformed(), 0);
}

#[test]
fn add_text_matches_adding_lines_one_by_one() {
    let mut by_line = Summary::new();
    for line in LOG_A.lines() {
        by_line.add_line(line);
    }
    assert_eq!(by_line, summarize(LOG_A));
}

#[test]
fn merge_equals_summarizing_concatenated_text() {
    let mut merged = summarize(LOG_A);
    merged.merge(summarize(LOG_B));

    let combined = summarize(&format!("{LOG_A}{LOG_B}"));
    assert_eq!(merged, combined);
    // Spot-check a target present in both inputs.
    assert_eq!(merged.target_count("db"), 3);
}

#[test]
fn merge_is_commutative() {
    let mut ab = summarize(LOG_A);
    ab.merge(summarize(LOG_B));
    let mut ba = summarize(LOG_B);
    ba.merge(summarize(LOG_A));
    assert_eq!(ab, ba);
}

#[test]
fn merging_empty_summary_changes_nothing() {
    let mut summary = summarize(LOG_A);
    summary.merge(Summary::new());
    assert_eq!(summary, summarize(LOG_A));

    let mut empty = Summary::new();
    empty.merge(summarize(LOG_A));
    assert_eq!(empty, summarize(LOG_A));
}

#[test]
fn text_report_lists_totals_then_levels() {
    let summary = summarize(LOG_A);
    assert_eq!(
        summary.to_string(),
        "total: 3\nmalformed: 2\ntrace: 0\ndebug: 0\ninfo: 1\nwarn: 1\nerror: 1"
    );
}

#[test]
fn json_report_is_single_line_with_fixed_key_order() {
    let summary = summarize(LOG_B);
    assert_eq!(
        summary.to_json(),
        r#"{"total":3,"malformed":1,"trace":1,"debug":1,"info":1,"warn":0,"error":0}"#
    );
    assert_eq!(
        Summary::new().to_json(),
        r#"{"total":0,"malformed":0,"trace":0,"debug":0,"info":0,"warn":0,"error":0}"#
    );
}

#[test]
fn add_reader_matches_add_text() {
    let mut from_reader = Summary::new();
    from_reader
        .add_reader(format!("{LOG_A}{LOG_B}").as_bytes())
        .unwrap();
    assert_eq!(from_reader, summarize(&format!("{LOG_A}{LOG_B}")));
}

#[test]
fn add_reader_handles_crlf_and_missing_final_newline() {
    let mut summary = Summary::new();
    summary
        .add_reader(&b"ts INFO a: m\r\n\r\nts WARN b: m"[..])
        .unwrap();
    assert_eq!(summary.records(), 2);
    assert_eq!(summary.malformed(), 0);
    assert_eq!(summary.target_count("b"), 1);
}

#[test]
fn add_reader_tolerates_invalid_utf8() {
    let mut summary = Summary::new();
    summary
        .add_reader(&b"ts INFO t: bad \xFF byte\n\xFF\xFE\n"[..])
        .unwrap();
    // The record survives with a replacement character in its message; the
    // line made only of invalid bytes is malformed rather than fatal.
    assert_eq!(summary.records(), 1);
    assert_eq!(summary.malformed(), 1);
}
