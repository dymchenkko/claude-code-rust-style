//! Integration tests for `parse_line` and `Level`.

use logsum::{Level, ParseError, Record, parse_line};

fn parse_err(line: &str) -> ParseError {
    match parse_line(line) {
        Ok(record) => panic!("expected {line:?} to be malformed, got {record:?}"),
        Err(err) => err,
    }
}

#[test]
fn parses_example_line() {
    let record =
        parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms").unwrap();
    assert_eq!(
        record,
        Record {
            timestamp: "2026-11-21T10:00:00Z",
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
    for (token, expected) in cases {
        let line = format!("t {token} app: hi");
        assert_eq!(parse_line(&line).unwrap().level, expected, "line {line:?}");
    }
}

#[test]
fn levels_are_ordered_by_severity() {
    assert!(Level::Trace < Level::Debug);
    assert!(Level::Debug < Level::Info);
    assert!(Level::Info < Level::Warn);
    assert!(Level::Warn < Level::Error);
    assert!(Level::ALL.is_sorted());
}

#[test]
fn level_display_round_trips_through_parser() {
    for level in Level::ALL {
        let line = format!("t {level} app: x");
        assert_eq!(parse_line(&line).unwrap().level, level);
    }
}

#[test]
fn empty_message_with_trailing_space() {
    let record = parse_line("t ERROR app: ").unwrap();
    assert_eq!(record.target, "app");
    assert_eq!(record.message, "");
}

#[test]
fn empty_message_without_trailing_space() {
    let record = parse_line("t ERROR app:").unwrap();
    assert_eq!(record.target, "app");
    assert_eq!(record.message, "");
}

#[test]
fn message_is_kept_verbatim() {
    let record = parse_line("t WARN app:  two leading spaces: and colons ").unwrap();
    assert_eq!(record.message, " two leading spaces: and colons ");
}

#[test]
fn target_may_contain_colons() {
    let record = parse_line("t DEBUG app::db: connected").unwrap();
    assert_eq!(record.target, "app::db");
    assert_eq!(record.message, "connected");
}

#[test]
fn strips_line_terminators() {
    assert_eq!(parse_line("t INFO app: hi\n").unwrap().message, "hi");
    assert_eq!(parse_line("t INFO app: hi\r\n").unwrap().message, "hi");
}

#[test]
fn rejects_empty_line() {
    assert!(parse_err("").is_empty_line());
    assert!(parse_err("\n").is_empty_line());
}

#[test]
fn rejects_missing_fields() {
    for line in [" INFO app: x", "t", "t ", "t INFO", "t INFO ", "t INFO : x"] {
        assert!(parse_err(line).is_missing_field(), "line {line:?}");
    }
}

#[test]
fn rejects_double_spaces_between_fields() {
    for line in ["t  INFO app: x", "t INFO  app: x"] {
        assert!(parse_err(line).is_missing_field(), "line {line:?}");
    }
}

#[test]
fn rejects_unknown_levels() {
    for level in ["info", "Info", "WARNING", "FATAL", "INFO:"] {
        let line = format!("t {level} app: x");
        let err = parse_err(&line);
        assert!(err.is_unknown_level(), "line {line:?}");
        assert!(
            err.to_string().contains(level),
            "reason {err} should name {level:?}"
        );
    }
}

#[test]
fn rejects_target_without_colon() {
    for line in [
        "t INFO app x",
        "t INFO app",
        "t INFO app:x",
        "t INFO app :x",
    ] {
        assert!(parse_err(line).is_missing_colon(), "line {line:?}");
    }
}

#[test]
fn errors_state_the_reason() {
    assert_eq!(parse_err("").to_string(), "empty line");
    assert_eq!(parse_err("t INFO").to_string(), "missing target");
    assert_eq!(
        parse_err("t INFO app x").to_string(),
        "target is not followed by `: `"
    );
}
