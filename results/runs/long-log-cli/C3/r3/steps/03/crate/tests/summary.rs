//! Integration tests for `Summary`.

use logsum::{Level, Summary};

const FILE_A: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 9ms
2026-11-21T10:00:02Z WARN db.pool: pool nearly exhausted
garbage
2026-11-21T10:00:03Z ERROR db.pool: connection refused
";

const FILE_B: &str = "\
2026-11-21T11:00:00Z DEBUG cache: miss
2026-11-21T11:00:01Z FATAL cache: unknown level
2026-11-21T11:00:02Z ERROR http.server: upstream timeout
";

fn summarize(text: &str) -> Summary {
    let mut summary = Summary::new();
    summary.add_text(text);
    summary
}

#[test]
fn counts_records_per_level() {
    let summary = summarize(FILE_A);
    assert_eq!(summary.count(Level::Trace), 0);
    assert_eq!(summary.count(Level::Debug), 0);
    assert_eq!(summary.count(Level::Info), 2);
    assert_eq!(summary.count(Level::Warn), 1);
    assert_eq!(summary.count(Level::Error), 1);
    assert_eq!(summary.records(), 4);
}

#[test]
fn counts_malformed_lines() {
    assert_eq!(summarize(FILE_A).malformed(), 1);
    assert_eq!(summarize(FILE_B).malformed(), 1);
}

#[test]
fn malformed_lines_do_not_count_towards_targets_or_levels() {
    let summary = summarize("t FATAL cache: boom\nt INFO nocolon here\n");
    assert_eq!(summary.malformed(), 2);
    assert_eq!(summary.records(), 0);
    assert_eq!(summary.targets().len(), 0);
}

#[test]
fn counts_records_per_target_in_name_order() {
    let summary = summarize(FILE_A);
    let targets: Vec<_> = summary.targets().collect();
    assert_eq!(targets, [("db.pool", 2), ("http.server", 2)]);
    assert_eq!(summary.target_count("db.pool"), 2);
    assert_eq!(summary.target_count("absent"), 0);
}

#[test]
fn per_target_counts_add_up_to_records() {
    let summary = summarize(FILE_A);
    let per_target: u64 = summary.targets().map(|(_, count)| count).sum();
    assert_eq!(per_target, summary.records());
}

#[test]
fn ignores_blank_lines() {
    let with_blanks = "\n\nt INFO app: a\n   \n\t\r\nt WARN app: b\r\n\n";
    let summary = summarize(with_blanks);
    assert_eq!(summary.records(), 2);
    assert_eq!(summary.malformed(), 0);
    assert_eq!(summary, summarize("t INFO app: a\nt WARN app: b\n"));
}

#[test]
fn empty_text_gives_empty_summary() {
    assert_eq!(summarize(""), Summary::new());
}

#[test]
fn handles_missing_final_newline_and_crlf() {
    let summary = summarize("t INFO app: a\r\nt ERROR app: b");
    assert_eq!(summary.count(Level::Info), 1);
    assert_eq!(summary.count(Level::Error), 1);
    assert_eq!(summary.malformed(), 0);
}

#[test]
fn merge_equals_summarizing_concatenation() {
    let mut merged = summarize(FILE_A);
    merged.merge(&summarize(FILE_B));
    assert_eq!(merged, summarize(&format!("{FILE_A}{FILE_B}")));

    assert_eq!(merged.count(Level::Error), 2);
    assert_eq!(merged.malformed(), 2);
    assert_eq!(merged.target_count("http.server"), 3);
    assert_eq!(merged.target_count("cache"), 1);
}

#[test]
fn merge_is_order_independent() {
    let mut ab = summarize(FILE_A);
    ab.merge(&summarize(FILE_B));
    let mut ba = summarize(FILE_B);
    ba.merge(&summarize(FILE_A));
    assert_eq!(ab, ba);
}

#[test]
fn merging_empty_summary_changes_nothing() {
    let mut summary = summarize(FILE_A);
    summary.merge(&Summary::new());
    assert_eq!(summary, summarize(FILE_A));

    let mut empty = Summary::new();
    empty.merge(&summarize(FILE_A));
    assert_eq!(empty, summarize(FILE_A));
}
