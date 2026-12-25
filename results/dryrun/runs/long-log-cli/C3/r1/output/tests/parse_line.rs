//! Tests for `parse_line` and `Level`.

use logsum::{Level, ParseError, parse_line};

fn parse_err(line: &str) -> ParseError {
    match parse_line(line) {
        Ok(record) => panic!("expected {line:?} to be malformed, got {record:?}"),
        Err(err) => err,
    }
}

#[test]
fn parses_well_formed_line() {
    let record =
        parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms").unwrap();
    assert_eq!(record.timestamp(), "2026-11-21T10:00:00Z");
    assert_eq!(record.level(), Level::Info);
    assert_eq!(record.target(), "http.server");
    assert_eq!(record.message(), "request served in 12ms");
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
    for (name, level) in cases {
        let line = format!("ts {name} t: m");
        assert_eq!(parse_line(&line).unwrap().level(), level, "line {line:?}");
    }
}

#[test]
fn message_may_be_empty() {
    let record = parse_line("ts WARN t: ").unwrap();
    assert_eq!(record.target(), "t");
    assert_eq!(record.message(), "");
}

#[test]
fn message_keeps_extra_spaces_and_colons() {
    let record = parse_line("ts INFO t:  indented: a  b ").unwrap();
    assert_eq!(record.message(), " indented: a  b ");
}

#[test]
fn target_may_contain_colons() {
    let record = parse_line("ts DEBUG my_app::db::pool: acquired").unwrap();
    assert_eq!(record.target(), "my_app::db::pool");
    assert_eq!(record.message(), "acquired");
}

#[test]
fn timestamp_is_not_validated_as_date() {
    let record = parse_line("not-a-date ERROR t: boom").unwrap();
    assert_eq!(record.timestamp(), "not-a-date");
}

#[test]
fn ignores_single_trailing_line_terminator() {
    assert_eq!(parse_line("ts INFO t: hello\n").unwrap().message(), "hello");
    assert_eq!(
        parse_line("ts INFO t: hello\r\n").unwrap().message(),
        "hello"
    );
    // Only one terminator is stripped; anything else belongs to the message.
    assert_eq!(
        parse_line("ts INFO t: hello\n\n").unwrap().message(),
        "hello\n"
    );
}

#[test]
fn empty_line_is_missing_timestamp() {
    assert!(parse_err("").is_missing_timestamp());
    assert!(parse_err("\n").is_missing_timestamp());
}

#[test]
fn leading_space_is_missing_timestamp() {
    assert!(parse_err(" ts INFO t: m").is_missing_timestamp());
}

#[test]
fn timestamp_alone_is_missing_level() {
    assert!(parse_err("2026-11-21T10:00:00Z").is_missing_level());
}

#[test]
fn double_space_before_level_is_missing_level() {
    assert!(parse_err("ts  INFO t: m").is_missing_level());
}

#[test]
fn unknown_or_lowercase_level_is_rejected() {
    for level in ["info", "Info", "NOTICE", "WARNING", "FATAL"] {
        let err = parse_err(&format!("ts {level} t: m"));
        assert!(err.is_unknown_level(), "level {level:?} gave {err}");
        assert!(
            err.to_string().contains(level),
            "reason {err} should name {level:?}"
        );
    }
}

#[test]
fn missing_target_is_rejected() {
    assert!(parse_err("ts INFO").is_missing_target());
    assert!(parse_err("ts INFO ").is_missing_target());
    assert!(parse_err("ts INFO  t: m").is_missing_target());
    assert!(parse_err("ts INFO : m").is_missing_target());
}

#[test]
fn target_without_colon_is_unterminated() {
    let err = parse_err("ts INFO http.server request served");
    assert!(err.is_unterminated_target());
    assert!(err.to_string().contains("http.server"));

    assert!(parse_err("ts INFO http.server").is_unterminated_target());
    // A space before the colon means the target token itself lacks the colon.
    assert!(parse_err("ts INFO t : m").is_unterminated_target());
}

#[test]
fn colon_without_following_space_is_rejected() {
    assert!(parse_err("ts INFO t:").is_missing_message_separator());
    assert!(parse_err("ts INFO t:\n").is_missing_message_separator());
    // `t:m` is a single token not ending in ':'.
    assert!(parse_err("ts INFO t:m").is_unterminated_target());
}

#[test]
fn error_reports_exactly_one_reason() {
    let err = parse_err("ts INFO t:");
    let flags = [
        err.is_missing_timestamp(),
        err.is_missing_level(),
        err.is_unknown_level(),
        err.is_missing_target(),
        err.is_unterminated_target(),
        err.is_missing_message_separator(),
    ];
    assert_eq!(flags.iter().filter(|&&f| f).count(), 1);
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
}

#[test]
fn level_display_round_trips_through_from_str() {
    for level in [
        Level::Trace,
        Level::Debug,
        Level::Info,
        Level::Warn,
        Level::Error,
    ] {
        assert_eq!(level.to_string().parse::<Level>().unwrap(), level);
    }
}

#[test]
fn level_from_str_rejects_unknown_names() {
    let err = "warn".parse::<Level>().unwrap_err();
    assert_eq!(err.input(), "warn");
}
