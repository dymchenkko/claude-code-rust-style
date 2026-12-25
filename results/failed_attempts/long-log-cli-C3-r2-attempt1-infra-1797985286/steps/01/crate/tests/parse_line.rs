//! Integration tests for `parse_line` and `Level`.

use logsum::{Level, ParseError, parse_line};

fn reason(line: &str) -> ParseError {
    parse_line(line).expect_err("line should be malformed")
}

#[test]
fn parses_example_line() {
    let r = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms").unwrap();
    assert_eq!(r.timestamp(), "2026-11-21T10:00:00Z");
    assert_eq!(r.level(), Level::Info);
    assert_eq!(r.target(), "http.server");
    assert_eq!(r.message(), "request served in 12ms");
}

#[test]
fn parses_every_level() {
    for (name, level) in [
        ("TRACE", Level::Trace),
        ("DEBUG", Level::Debug),
        ("INFO", Level::Info),
        ("WARN", Level::Warn),
        ("ERROR", Level::Error),
    ] {
        let line = format!("t {name} x: m");
        assert_eq!(parse_line(&line).unwrap().level(), level, "{line}");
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
fn level_display_round_trips_through_from_str() {
    for level in Level::ALL {
        assert_eq!(level.to_string().parse::<Level>().unwrap(), level);
    }
}

#[test]
fn message_may_be_empty() {
    assert_eq!(parse_line("t INFO x: ").unwrap().message(), "");
    assert_eq!(parse_line("t INFO x:").unwrap().message(), "");
}

#[test]
fn message_keeps_inner_and_extra_spaces_and_colons() {
    let r = parse_line("t WARN x:  padded: a  b ").unwrap();
    assert_eq!(r.message(), " padded: a  b ");
}

#[test]
fn target_may_contain_colons() {
    let r = parse_line("t DEBUG app::db: query").unwrap();
    assert_eq!(r.target(), "app::db");
    assert_eq!(r.message(), "query");
}

#[test]
fn timestamp_is_not_validated() {
    assert_eq!(
        parse_line("whenever INFO x: m").unwrap().timestamp(),
        "whenever"
    );
}

#[test]
fn trailing_line_terminator_is_ignored() {
    assert_eq!(parse_line("t INFO x: m\n").unwrap().message(), "m");
    assert_eq!(parse_line("t INFO x: m\r\n").unwrap().message(), "m");
}

#[test]
fn rejects_empty_line() {
    assert!(reason("").is_empty_line());
    assert!(reason("\n").is_empty_line());
}

#[test]
fn rejects_missing_fields() {
    for line in [
        "t",
        "t ",
        "t INFO",
        "t INFO ",
        " INFO x: m",
        "t  INFO x: m",
        "t INFO  x: m",
    ] {
        let err = reason(line);
        assert!(err.is_missing_field(), "{line:?}: {err}");
    }
    assert_eq!(reason("t").to_string(), "missing level");
    assert_eq!(reason("t INFO").to_string(), "missing target");
    assert_eq!(reason(" INFO x: m").to_string(), "missing timestamp");
}

#[test]
fn rejects_empty_target_name() {
    let err = reason("t INFO : m");
    assert!(err.is_missing_field());
    assert_eq!(err.to_string(), "missing target");
}

#[test]
fn rejects_unknown_or_lowercase_level() {
    for level in ["info", "Info", "NOTICE", "WARNING", "FATAL"] {
        let err = reason(&format!("t {level} x: m"));
        assert!(err.is_unknown_level(), "{level}: {err}");
        assert!(err.to_string().contains(level), "{err}");
    }
}

#[test]
fn rejects_target_without_colon() {
    let err = reason("t INFO http.server request served");
    assert!(err.is_missing_colon());
    assert_eq!(
        err.to_string(),
        r#"target "http.server" is not followed by ':'"#
    );
}

#[test]
fn rejects_space_before_colon() {
    assert!(reason("t INFO x : m").is_missing_colon());
}
