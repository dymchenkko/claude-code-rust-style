//! Tests for `parse_line` and `Level`.

use logsum::{Level, parse_line};

const ALL_LEVELS: [Level; 5] = [
    Level::Trace,
    Level::Debug,
    Level::Info,
    Level::Warn,
    Level::Error,
];

/// Asserts that `line` is rejected with a reason containing `reason`.
fn assert_malformed(line: &str, reason: &str) {
    let err = parse_line(line).expect_err(line);
    let msg = err.to_string();
    assert!(
        msg.contains(reason),
        "line {line:?}: got {msg:?}, want {reason:?}"
    );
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
    for level in ALL_LEVELS {
        let line = format!("t {level} app: hi");
        assert_eq!(parse_line(&line).unwrap().level(), level);
    }
}

#[test]
fn levels_ordered_by_severity() {
    assert!(ALL_LEVELS.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(ALL_LEVELS.iter().max(), Some(&Level::Error));
    assert!(Level::Info < Level::Warn);
}

#[test]
fn level_round_trips_through_string() {
    for level in ALL_LEVELS {
        assert_eq!(level.to_string().parse::<Level>().unwrap(), level);
    }
}

#[test]
fn level_parsing_is_case_sensitive() {
    for name in ["info", "Info"] {
        let err = name.parse::<Level>().unwrap_err();
        assert!(err.to_string().contains(&format!("unknown level `{name}`")));
    }
}

#[test]
fn empty_message_is_allowed() {
    let r = parse_line("t WARN app: ").unwrap();
    assert_eq!(r.message(), "");
}

#[test]
fn message_keeps_colons_and_extra_spaces() {
    let r = parse_line("t ERROR db: failed:  retry at 10:00 ").unwrap();
    assert_eq!(r.target(), "db");
    assert_eq!(r.message(), "failed:  retry at 10:00 ");
}

#[test]
fn target_may_contain_colons() {
    let r = parse_line("t DEBUG my_app::db::pool: acquired").unwrap();
    assert_eq!(r.target(), "my_app::db::pool");
    assert_eq!(r.message(), "acquired");
}

#[test]
fn timestamp_is_any_token() {
    let r = parse_line("1700000000.123 INFO a: b").unwrap();
    assert_eq!(r.timestamp(), "1700000000.123");
}

#[test]
fn trailing_line_terminator_is_ignored() {
    assert_eq!(parse_line("t INFO a: b\n").unwrap().message(), "b");
    assert_eq!(parse_line("t INFO a: b\r\n").unwrap().message(), "b");
}

#[test]
fn display_reproduces_line() {
    for line in [
        "2026-11-21T10:00:00Z INFO http.server: request served in 12ms",
        "t TRACE x::y: ",
        "t ERROR a:  two  spaces ",
    ] {
        assert_eq!(parse_line(line).unwrap().to_string(), line);
    }
}

#[test]
fn rejects_empty_line() {
    assert_malformed("", "line is empty");
    assert_malformed("\n", "line is empty");
}

#[test]
fn rejects_missing_timestamp() {
    assert_malformed(" INFO a: b", "missing timestamp");
}

#[test]
fn rejects_missing_level() {
    assert_malformed("2026-11-21T10:00:00Z", "missing level");
    assert_malformed("t ", "missing level");
    assert_malformed("t  INFO a: b", "missing level");
}

#[test]
fn rejects_unknown_level() {
    assert_malformed("t NOTICE a: b", "unknown level `NOTICE`");
    assert_malformed("t info a: b", "unknown level `info`");
    assert_malformed("t WARNING a: b", "unknown level `WARNING`");
}

#[test]
fn rejects_missing_target() {
    assert_malformed("t INFO", "missing target");
    assert_malformed("t INFO ", "missing target");
    assert_malformed("t INFO  a: b", "missing target");
}

#[test]
fn rejects_target_without_colon() {
    assert_malformed("t INFO app message", "target `app` is not followed by `:`");
    assert_malformed("t INFO app :message", "target `app` is not followed by `:`");
    assert_malformed("t INFO app", "target `app` is not followed by `:`");
}

#[test]
fn rejects_empty_target() {
    assert_malformed("t INFO : message", "target before `:` is empty");
}

#[test]
fn rejects_missing_space_before_message() {
    assert_malformed(
        "t INFO app:message",
        "target `app:message` is not followed by `:`",
    );
    assert_malformed("t INFO app:", "missing space after `target:`");
}
