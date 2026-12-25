//! Integration tests for `logsum::Summary`.

use logsum::{Level, Summary};

const FILE_A: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 8ms
2026-11-21T10:00:02Z WARN db.pool: pool nearly exhausted
garbage
2026-11-21T10:00:03Z ERROR db.pool: connection refused
";

const FILE_B: &str = "\
2026-11-21T11:00:00Z DEBUG cache: miss
2026-11-21T11:00:01Z NOTICE cache: unknown level
2026-11-21T11:00:02Z ERROR db.pool: connection refused
2026-11-21T11:00:03Z TRACE http.server: headers parsed
";

#[test]
fn empty_text_gives_empty_summary() {
    let summary = Summary::from_text("");
    assert_eq!(summary, Summary::new());
    assert_eq!(summary.records(), 0);
    assert_eq!(summary.malformed(), 0);
    assert_eq!(summary.targets().count(), 0);
}

#[test]
fn counts_records_per_level() {
    let summary = Summary::from_text(FILE_A);
    assert_eq!(summary.count(Level::Trace), 0);
    assert_eq!(summary.count(Level::Debug), 0);
    assert_eq!(summary.count(Level::Info), 2);
    assert_eq!(summary.count(Level::Warn), 1);
    assert_eq!(summary.count(Level::Error), 1);
    assert_eq!(summary.records(), 4);
}

#[test]
fn counts_malformed_lines() {
    assert_eq!(Summary::from_text(FILE_A).malformed(), 1);
    assert_eq!(Summary::from_text(FILE_B).malformed(), 1);
}

#[test]
fn counts_records_per_target_sorted_by_name() {
    let summary = Summary::from_text(FILE_A);
    assert_eq!(summary.target_count("http.server"), 2);
    assert_eq!(summary.target_count("db.pool"), 2);
    assert_eq!(summary.target_count("missing"), 0);
    let targets: Vec<_> = summary.targets().collect();
    assert_eq!(targets, [("db.pool", 2), ("http.server", 2)]);
}

#[test]
fn malformed_lines_do_not_count_towards_targets() {
    let summary = Summary::from_text(FILE_B);
    // The NOTICE line names `cache` but is malformed.
    assert_eq!(summary.target_count("cache"), 1);
}

#[test]
fn blank_lines_are_ignored() {
    let text = "\n\n   \n\t\n2026-11-21T10:00:00Z INFO app: hi\n \t \n\n";
    let summary = Summary::from_text(text);
    assert_eq!(summary.records(), 1);
    assert_eq!(summary.malformed(), 0);
}

#[test]
fn handles_crlf_and_missing_final_newline() {
    let summary = Summary::from_text(
        "2026-11-21T10:00:00Z INFO app: a\r\n\r\n2026-11-21T10:00:01Z INFO app: b",
    );
    assert_eq!(summary.count(Level::Info), 2);
    assert_eq!(summary.malformed(), 0);
}

#[test]
fn indented_line_is_malformed_not_blank() {
    let summary = Summary::from_text("  2026-11-21T10:00:00Z INFO app: hi\n");
    assert_eq!(summary.records(), 0);
    assert_eq!(summary.malformed(), 1);
}

#[test]
fn add_line_and_add_text_match_from_text() {
    let mut by_line = Summary::new();
    for line in FILE_A.lines() {
        by_line.add_line(line);
    }
    let mut by_text = Summary::new();
    by_text.add_text(FILE_A);
    assert_eq!(by_line, Summary::from_text(FILE_A));
    assert_eq!(by_text, Summary::from_text(FILE_A));
}

#[test]
fn merge_equals_summary_of_concatenation() {
    let mut merged = Summary::from_text(FILE_A);
    merged.merge(Summary::from_text(FILE_B));
    assert_eq!(merged, Summary::from_text(&format!("{FILE_A}{FILE_B}")));

    assert_eq!(merged.count(Level::Error), 2);
    assert_eq!(merged.malformed(), 2);
    let targets: Vec<_> = merged.targets().collect();
    assert_eq!(targets, [("cache", 1), ("db.pool", 3), ("http.server", 3)]);
}

#[test]
fn merge_is_order_independent() {
    let mut ab = Summary::from_text(FILE_A);
    ab.merge(Summary::from_text(FILE_B));
    let mut ba = Summary::from_text(FILE_B);
    ba.merge(Summary::from_text(FILE_A));
    assert_eq!(ab, ba);
}

#[test]
fn merging_empty_summary_is_identity() {
    let original = Summary::from_text(FILE_A);

    let mut merged = original.clone();
    merged.merge(Summary::new());
    assert_eq!(merged, original);

    let mut from_empty = Summary::new();
    from_empty.merge(original.clone());
    assert_eq!(from_empty, original);
}
