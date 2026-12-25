//! Tests for loading and writing settings as JSON.

use svcsettings::{ParseError, Settings};

fn parse_err(text: &str) -> ParseError {
    Settings::from_json(text).expect_err("input should be rejected")
}

fn sample() -> Settings {
    Settings {
        service_name: "billing \"eu\" \u{1F4B6}".to_owned(),
        port: 65535,
        workers: 1,
        tags: vec!["prod".to_owned(), String::new(), "a\nb".to_owned()],
    }
}

#[test]
fn parses_all_fields() {
    let s = Settings::from_json(
        r#"{"service_name": "api", "port": 8080, "workers": 4, "tags": ["x", "y"]}"#,
    )
    .unwrap();
    assert_eq!(
        s,
        Settings {
            service_name: "api".to_owned(),
            port: 8080,
            workers: 4,
            tags: vec!["x".to_owned(), "y".to_owned()],
        }
    );
}

#[test]
fn tags_default_to_empty() {
    let s = Settings::from_json(r#"{"service_name": "api", "port": 1, "workers": 1}"#).unwrap();
    assert!(s.tags.is_empty());
}

#[test]
fn accepts_owned_string_input() {
    let text = String::from(r#"{"service_name": "api", "port": 1, "workers": 1}"#);
    assert!(Settings::from_json(text).is_ok());
}

#[test]
fn round_trips() {
    let s = sample();
    assert_eq!(Settings::from_json(s.to_json()).unwrap(), s);
}

#[test]
fn round_trips_empty_tags() {
    let s = Settings {
        tags: vec![],
        ..sample()
    };
    assert_eq!(Settings::from_json(s.to_json()).unwrap(), s);
}

#[test]
fn output_is_pretty_printed() {
    let text = sample().to_json();
    assert!(
        text.lines().count() > 1,
        "expected multi-line output: {text}"
    );
    assert!(
        text.contains("\n  \"port\": 65535"),
        "expected indented fields: {text}"
    );
}

#[test]
fn rejects_unknown_field() {
    let e = parse_err(r#"{"service_name": "api", "port": 1, "workers": 1, "debug": true}"#);
    assert!(e.is_invalid());
    assert!(e.to_string().contains("debug"), "{e}");
}

#[test]
fn rejects_missing_required_fields() {
    for (text, field) in [
        (r#"{"port": 1, "workers": 1}"#, "service_name"),
        (r#"{"service_name": "api", "workers": 1}"#, "port"),
        (r#"{"service_name": "api", "port": 1}"#, "workers"),
    ] {
        let e = parse_err(text);
        assert!(e.is_invalid());
        let msg = e.to_string();
        assert!(msg.contains("missing") && msg.contains(field), "{msg}");
    }
}

#[test]
fn rejects_wrong_types() {
    for text in [
        r#"{"service_name": 5, "port": 1, "workers": 1}"#,
        r#"{"service_name": "api", "port": "80", "workers": 1}"#,
        r#"{"service_name": "api", "port": 80.5, "workers": 1}"#,
        r#"{"service_name": "api", "port": 1, "workers": true}"#,
        r#"{"service_name": "api", "port": 1, "workers": 1, "tags": "x"}"#,
        r#"{"service_name": "api", "port": 1, "workers": 1, "tags": [1]}"#,
        r#"{"service_name": "api", "port": 1, "workers": 1, "tags": null}"#,
        r#"["api", 1, 1]"#,
        "42",
    ] {
        let e = parse_err(text);
        assert!(e.is_invalid(), "{text}: {e}");
        assert!(e.to_string().contains("invalid type"), "{text}: {e}");
    }
}

#[test]
fn rejects_port_out_of_range() {
    for (port, shown) in [("0", "0"), ("65536", "65536"), ("-1", "-1")] {
        let e = parse_err(&format!(
            r#"{{"service_name": "api", "port": {port}, "workers": 1}}"#
        ));
        assert_eq!(e.field(), Some("port"));
        let msg = e.to_string();
        assert!(
            msg.contains("port") && msg.contains(shown) && msg.contains("1 to 65535"),
            "{msg}"
        );
    }
}

#[test]
fn port_bounds_are_inclusive() {
    for port in [1, 65535] {
        let s = Settings::from_json(format!(
            r#"{{"service_name": "api", "port": {port}, "workers": 1}}"#
        ))
        .unwrap();
        assert_eq!(u32::from(s.port), port);
    }
}

#[test]
fn rejects_zero_or_negative_workers() {
    for workers in ["0", "-3", "4294967296"] {
        let e = parse_err(&format!(
            r#"{{"service_name": "api", "port": 1, "workers": {workers}}}"#
        ));
        assert_eq!(e.field(), Some("workers"));
        assert!(e.to_string().contains(workers), "{e}");
    }
}

#[test]
fn rejects_integer_beyond_i64() {
    let e = parse_err(r#"{"service_name": "api", "port": 99999999999999999999, "workers": 1}"#);
    assert!(e.is_invalid());
}

#[test]
fn rejects_malformed_json_with_position() {
    let e = parse_err("{\n  \"service_name\": \"api\",\n  \"port\": 1,,\n}");
    assert!(e.is_syntax());
    assert_eq!(e.line(), Some(3));
    assert!(e.to_string().contains("line 3"), "{e}");
}

#[test]
fn rejects_truncated_and_empty_input() {
    for text in ["", "{\"service_name\": \"api\"", "   "] {
        assert!(parse_err(text).is_syntax(), "{text:?}");
    }
}

#[test]
fn rejects_trailing_content() {
    let e = parse_err(r#"{"service_name": "api", "port": 1, "workers": 1} {}"#);
    assert!(e.is_syntax());
}

#[test]
fn rejects_duplicate_fields() {
    let e = parse_err(r#"{"service_name": "a", "service_name": "b", "port": 1, "workers": 1}"#);
    assert!(e.to_string().contains("duplicate"), "{e}");
}
