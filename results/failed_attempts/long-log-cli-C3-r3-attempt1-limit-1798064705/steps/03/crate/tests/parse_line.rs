//! Integration tests for `logsum::parse_line` and `logsum::Level`.

use logsum::{Level, Record, parse_line};

const TS: &str = "2026-11-21T10:00:00Z";

fn reason(line: &str) -> String {
    parse_line(line)
        .expect_err("line should be malformed")
        .to_string()
}

#[test]
fn parses_example_line() {
    let record =
        parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms").unwrap();
    assert_eq!(
        record,
        Record {
            timestamp: TS,
            level: Level::Info,
            target: "http.server",
            message: "request served in 12ms",
        }
    );
}

#[test]
fn parses_every_level() {
    let cases = [
        ("TRACE", Level::Trace),
        ("DEBUG", Level::Debug),
        ("INFO", Level::Info),
        ("WARN", Level::Warn),
        ("ERROR", Level::Error),
    ];
    for (token, level) in cases {
        let line = format!("{TS} {token} app: hi");
        assert_eq!(parse_line(&line).unwrap().level, level, "{line}");
    }
}

#[test]
fn levels_are_ordered_by_severity() {
    let ascending = [
        Level::Trace,
        Level::Debug,
        Level::Info,
        Level::Warn,
        Level::Error,
    ];
    assert!(ascending.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(ascending.iter().max(), Some(&Level::Error));
}

#[test]
fn level_display_round_trips_through_parse() {
    for level in [
        Level::Trace,
        Level::Debug,
        Level::Info,
        Level::Warn,
        Level::Error,
    ] {
        let line = format!("{TS} {level} app: hi");
        assert_eq!(parse_line(&line).unwrap().level, level);
    }
}

#[test]
fn message_may_be_empty() {
    let line = format!("{TS} WARN app: ");
    let record = parse_line(&line).unwrap();
    assert_eq!(record.target, "app");
    assert_eq!(record.message, "");
}

#[test]
fn message_is_kept_verbatim() {
    let line = format!("{TS} ERROR app: a:  b: c ");
    let record = parse_line(&line).unwrap();
    assert_eq!(record.message, "a:  b: c ");
}

#[test]
fn target_may_contain_colons() {
    let line = format!("{TS} DEBUG app::db: connected");
    let record = parse_line(&line).unwrap();
    assert_eq!(record.target, "app::db");
    assert_eq!(record.message, "connected");
}

#[test]
fn timestamp_is_not_validated() {
    let record = parse_line("yesterday INFO app: hi").unwrap();
    assert_eq!(record.timestamp, "yesterday");
}

#[test]
fn rejects_empty_line() {
    assert_eq!(reason(""), "line is empty");
}

#[test]
fn rejects_leading_space() {
    assert_eq!(
        reason(&format!(" {TS} INFO app: hi")),
        "line starts with a space instead of a timestamp"
    );
}

#[test]
fn rejects_line_with_only_timestamp() {
    assert_eq!(reason(TS), "missing level after timestamp");
}

#[test]
fn rejects_unknown_level() {
    assert_eq!(
        reason(&format!("{TS} NOTICE app: hi")),
        r#"unknown level "NOTICE""#
    );
}

#[test]
fn rejects_lowercase_level() {
    assert_eq!(
        reason(&format!("{TS} info app: hi")),
        r#"unknown level "info""#
    );
}

#[test]
fn rejects_double_space_before_level() {
    assert_eq!(
        reason(&format!("{TS}  INFO app: hi")),
        r#"unknown level """#
    );
}

#[test]
fn rejects_missing_target() {
    assert_eq!(reason(&format!("{TS} INFO")), "missing target after level");
}

#[test]
fn rejects_target_without_colon() {
    assert_eq!(
        reason(&format!("{TS} INFO app hi")),
        "target is not followed by ':'"
    );
    assert_eq!(
        reason(&format!("{TS} INFO app")),
        "target is not followed by ':'"
    );
}

#[test]
fn rejects_empty_target() {
    assert_eq!(reason(&format!("{TS} INFO : hi")), "target is empty");
    assert_eq!(
        reason(&format!("{TS} INFO  app: hi")),
        "target is not followed by ':'"
    );
}

#[test]
fn rejects_missing_space_after_colon() {
    assert_eq!(
        reason(&format!("{TS} INFO app:")),
        "missing space after target's ':'"
    );
}

#[test]
fn colon_inside_token_is_part_of_target() {
    // Targets may contain colons, so `app:hi` is one target token lacking its `:`.
    assert_eq!(
        reason(&format!("{TS} INFO app:hi")),
        "target is not followed by ':'"
    );
}

#[test]
fn all_lists_each_level_once_in_ascending_order() {
    assert!(Level::ALL.windows(2).all(|pair| pair[0] < pair[1]));
    for level in [
        Level::Trace,
        Level::Debug,
        Level::Info,
        Level::Warn,
        Level::Error,
    ] {
        assert!(Level::ALL.contains(&level));
    }
}
