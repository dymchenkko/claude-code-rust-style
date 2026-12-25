//! Tests for `Summary`.

use logsum::{Level, Summary};

const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 8ms
2026-11-21T10:00:02Z WARN db::pool: pool nearly exhausted

2026-11-21T10:00:03Z ERROR db::pool: connection lost
this line is not a log record
2026-11-21T10:00:04Z NOTICE http.server: unknown level
2026-11-21T10:00:05Z DEBUG cache: miss
";

#[test]
fn counts_sample_file() {
    let s = Summary::from_text(SAMPLE);
    assert_eq!(
        s.levels().collect::<Vec<_>>(),
        [
            (Level::Trace, 0),
            (Level::Debug, 1),
            (Level::Info, 2),
            (Level::Warn, 1),
            (Level::Error, 1),
        ]
    );
    assert_eq!(s.records(), 5);
    assert_eq!(s.malformed(), 2);
    assert_eq!(
        s.targets().collect::<Vec<_>>(),
        [("cache", 1), ("db::pool", 2), ("http.server", 2)]
    );
}

#[test]
fn empty_summary_has_no_counts() {
    let s = Summary::new();
    assert_eq!(s, Summary::from_text(""));
    assert_eq!(s.records(), 0);
    assert_eq!(s.malformed(), 0);
    assert!(s.levels().all(|(_, n)| n == 0));
    assert_eq!(s.targets().count(), 0);
    assert_eq!(s.target_count("anything"), 0);
}

#[test]
fn blank_lines_are_ignored() {
    let s = Summary::from_text("\n   \n\t\n\r\nt INFO a: x\n\n");
    assert_eq!(s.records(), 1);
    assert_eq!(s.malformed(), 0);
}

#[test]
fn malformed_lines_do_not_count_towards_targets() {
    let s = Summary::from_text("t BOGUS app: x\nt INFO app x\n");
    assert_eq!(s.malformed(), 2);
    assert_eq!(s.records(), 0);
    assert_eq!(s.target_count("app"), 0);
}

#[test]
fn crlf_line_endings_are_accepted() {
    let s = Summary::from_text("t INFO a: x\r\nt WARN b: y\r\n");
    assert_eq!(s.records(), 2);
    assert_eq!(s.malformed(), 0);
}

#[test]
fn last_line_without_newline_is_counted() {
    assert_eq!(Summary::from_text("t INFO a: x\nt INFO a: y").records(), 2);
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
fn merging_split_input_equals_summarizing_whole() {
    let lines: Vec<&str> = SAMPLE.lines().collect();
    let whole = Summary::from_text(SAMPLE);
    for split in 0..=lines.len() {
        let (a, b) = lines.split_at(split);
        let mut merged = Summary::from_text(&a.join("\n"));
        merged.merge(Summary::from_text(&b.join("\n")));
        assert_eq!(merged, whole, "split at line {split}");
    }
}

#[test]
fn merge_is_commutative() {
    let a = Summary::from_text("t INFO x: 1\nt WARN y: 2\nbad\n");
    let b = Summary::from_text("t INFO y: 3\nt ERROR z: 4\n");
    let mut ab = a.clone();
    ab.merge(b.clone());
    let mut ba = b;
    ba.merge(a);
    assert_eq!(ab, ba);
    assert_eq!(ab.target_count("y"), 2);
}

#[test]
fn merging_empty_summary_changes_nothing() {
    let s = Summary::from_text(SAMPLE);
    let mut merged = s.clone();
    merged.merge(Summary::new());
    assert_eq!(merged, s);

    let mut into_empty = Summary::new();
    into_empty.merge(s.clone());
    assert_eq!(into_empty, s);
}

#[test]
fn records_equals_sum_of_target_counts() {
    let s = Summary::from_text(SAMPLE);
    assert_eq!(s.records(), s.targets().map(|(_, n)| n).sum::<u64>());
}
