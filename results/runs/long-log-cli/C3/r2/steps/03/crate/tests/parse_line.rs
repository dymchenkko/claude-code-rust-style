//! Tests for `parse_line` and `Level`.

use logsum::{Level, ParseError, parse_line};

fn reason(line: &str) -> String {
    parse_line(line).unwrap_err().to_string()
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
fn parses_every_level_name() {
    for (name, level) in [
        ("TRACE", Level::Trace),
        ("DEBUG", Level::Debug),
        ("INFO", Level::Info),
        ("WARN", Level::Warn),
        ("ERROR", Level::Error),
    ] {
        let line = format!("t {name} app: m");
        let record = parse_line(&line).unwrap();
        assert_eq!(record.level(), level, "{name}");
        // Display round-trips back to the token used in log lines.
        assert_eq!(level.to_string(), name);
    }
}

#[test]
fn levels_are_ordered_by_severity() {
    let mut levels = [
        Level::Error,
        Level::Info,
        Level::Trace,
        Level::Warn,
        Level::Debug,
    ];
    levels.sort();
    assert_eq!(
        levels,
        [
            Level::Trace,
            Level::Debug,
            Level::Info,
            Level::Warn,
            Level::Error
        ]
    );
    assert!(Level::Warn >= Level::Warn);
    assert!(Level::Info < Level::Warn);
}

#[test]
fn empty_message_is_allowed() {
    let record = parse_line("t DEBUG app: ").unwrap();
    assert_eq!(record.message(), "");
}

#[test]
fn message_keeps_spaces_and_colons() {
    let record = parse_line("t ERROR app: failed: code 7  (retrying) ").unwrap();
    assert_eq!(record.message(), "failed: code 7  (retrying) ");

    let record = parse_line("t ERROR app:  leading").unwrap();
    assert_eq!(record.message(), " leading");
}

#[test]
fn target_may_contain_colons() {
    let record = parse_line("t WARN app::db::pool: slow").unwrap();
    assert_eq!(record.target(), "app::db::pool");
    assert_eq!(record.message(), "slow");
}

#[test]
fn timestamp_is_not_validated_as_date() {
    let record = parse_line("whenever INFO app: m").unwrap();
    assert_eq!(record.timestamp(), "whenever");
}

#[test]
fn record_borrows_from_line() {
    let line = String::from("t INFO app: hello");
    let record = parse_line(&line).unwrap();
    assert!(
        line.as_bytes()
            .as_ptr_range()
            .contains(&record.message().as_ptr())
    );
}

#[test]
fn rejects_empty_line() {
    assert_eq!(reason(""), "malformed log line: missing timestamp");
}

#[test]
fn rejects_truncated_lines() {
    assert_eq!(
        reason("2026-11-21T10:00:00Z"),
        "malformed log line: missing level"
    );
    assert_eq!(reason("t INFO"), "malformed log line: missing target");
    assert_eq!(
        reason("t INFO app"),
        "malformed log line: target is not followed by `:`"
    );
    assert_eq!(
        reason("t INFO app:"),
        "malformed log line: missing space between `<target>:` and the message"
    );
}

#[test]
fn rejects_empty_fields_from_extra_spaces() {
    assert!(reason(" INFO app: m").contains("empty timestamp"));
    assert!(reason("t  INFO app: m").contains("empty level"));
    assert!(reason("t INFO  app: m").contains("empty target"));
    assert!(reason("t INFO : m").contains("empty target"));
    assert!(reason("t ").contains("empty level"));
}

#[test]
fn rejects_unknown_or_lowercase_levels() {
    for token in ["NOTICE", "info", "Info", "WARNING", "FATAL"] {
        let err = parse_line(&format!("t {token} app: m")).unwrap_err();
        assert!(err.is_unknown_level(), "{token}");
        assert!(
            err.to_string()
                .contains(&format!("unknown level `{token}`")),
            "{err}"
        );
    }
}

#[test]
fn rejects_target_without_colon() {
    let err = parse_line("t INFO app message").unwrap_err();
    assert!(!err.is_unknown_level());
    assert_eq!(
        err.to_string(),
        "malformed log line: target is not followed by `:`"
    );
}

#[test]
fn rejects_tab_separators() {
    // Only ' ' separates fields, so `t\tINFO` is read as the timestamp and
    // `app:` lands in the level position.
    let err = parse_line("t\tINFO app: m").unwrap_err();
    assert!(err.to_string().contains("unknown level `app:`"), "{err}");
}

#[test]
fn error_is_std_error() {
    fn assert_error<E: std::error::Error + Send + Sync + 'static>() {}
    assert_error::<ParseError>();
}
