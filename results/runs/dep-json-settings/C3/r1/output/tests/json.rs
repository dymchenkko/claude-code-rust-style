use svcsettings::{ParseError, Settings};

fn parse_err(text: &str) -> ParseError {
    Settings::from_json(text).expect_err("input should be rejected")
}

fn sample() -> Settings {
    Settings {
        service_name: "billing \"eu\" \u{e9}".to_owned(),
        port: 65535,
        workers: 1,
        tags: vec!["a".to_owned(), "b\nc".to_owned()],
    }
}

#[test]
fn parses_all_fields() {
    let s = Settings::from_json(
        r#"{"service_name": "api", "port": 1, "workers": 16, "tags": ["x", "y"]}"#,
    )
    .unwrap();
    assert_eq!(
        s,
        Settings {
            service_name: "api".to_owned(),
            port: 1,
            workers: 16,
            tags: vec!["x".to_owned(), "y".to_owned()],
        }
    );
}

#[test]
fn tags_default_to_empty() {
    let s = Settings::from_json(r#"{"service_name": "api", "port": 80, "workers": 2}"#).unwrap();
    assert!(s.tags.is_empty());
}

#[test]
fn round_trips() {
    for settings in [
        sample(),
        Settings {
            tags: vec![],
            ..sample()
        },
    ] {
        assert_eq!(Settings::from_json(settings.to_json()).unwrap(), settings);
    }
}

#[test]
fn output_is_pretty_printed() {
    let text = sample().to_json();
    assert!(text.lines().count() > 1);
    assert!(text.contains("\n  \"port\": 65535"));
}

#[test]
fn rejects_unknown_field() {
    let err = parse_err(r#"{"service_name": "a", "port": 80, "workers": 1, "worker": 2}"#);
    assert!(err.is_invalid());
    assert!(err.to_string().contains("unknown field `worker`"), "{err}");
}

#[test]
fn rejects_missing_required_fields() {
    for (text, field) in [
        (r#"{"port": 80, "workers": 1}"#, "service_name"),
        (r#"{"service_name": "a", "workers": 1}"#, "port"),
        (r#"{"service_name": "a", "port": 80}"#, "workers"),
    ] {
        let err = parse_err(text);
        assert!(err.is_invalid());
        assert!(
            err.to_string()
                .contains(&format!("missing field `{field}`")),
            "{err}"
        );
    }
}

#[test]
fn rejects_wrong_types() {
    for text in [
        r#"{"service_name": 5, "port": 80, "workers": 1}"#,
        r#"{"service_name": "a", "port": "80", "workers": 1}"#,
        r#"{"service_name": "a", "port": 80.5, "workers": 1}"#,
        r#"{"service_name": "a", "port": 80, "workers": true}"#,
        r#"{"service_name": "a", "port": 80, "workers": 1, "tags": "x"}"#,
        r#"{"service_name": "a", "port": 80, "workers": 1, "tags": [1]}"#,
        r#"{"service_name": "a", "port": 80, "workers": 1, "tags": null}"#,
    ] {
        let err = parse_err(text);
        assert!(err.is_invalid(), "{text}");
        assert!(err.to_string().contains("invalid type"), "{text}: {err}");
    }
}

#[test]
fn rejects_non_object_top_level() {
    for text in [r#"["a", 80, 1]"#, r#" ["a", 80, 1, []]"#, "42", "null"] {
        let err = parse_err(text);
        assert!(err.is_invalid(), "{text}");
    }
    assert!(
        parse_err(r#"["a", 80, 1]"#)
            .to_string()
            .contains("expected a JSON object")
    );
}

#[test]
fn rejects_out_of_range_port() {
    for port in ["0", "-1", "65536", "99999999999"] {
        let err = parse_err(&format!(
            r#"{{"service_name": "a", "port": {port}, "workers": 1}}"#
        ));
        assert!(err.is_invalid());
        let msg = err.to_string();
        assert!(msg.contains("`port` must be between 1 and 65535"), "{msg}");
        assert!(msg.contains(&format!("got {port}")), "{msg}");
    }
}

#[test]
fn rejects_out_of_range_workers() {
    for workers in ["0", "-3", "4294967296"] {
        let err = parse_err(&format!(
            r#"{{"service_name": "a", "port": 80, "workers": {workers}}}"#
        ));
        assert!(
            err.to_string().contains("`workers` must be between 1 and"),
            "{err}"
        );
    }
}

#[test]
fn accepts_range_boundaries() {
    let s = Settings::from_json(r#"{"service_name": "a", "port": 65535, "workers": 4294967295}"#)
        .unwrap();
    assert_eq!((s.port, s.workers), (u16::MAX, u32::MAX));
}

#[test]
fn rejects_numbers_beyond_i64() {
    let err = parse_err(r#"{"service_name": "a", "port": 18446744073709551615, "workers": 1}"#);
    assert!(err.is_invalid());
    assert!(
        err.to_string().contains("port") || err.line().is_some(),
        "{err}"
    );
}

#[test]
fn reports_malformed_json_with_position() {
    let err = parse_err("{\n  \"service_name\": \"a\",\n  \"port\": 80,,\n}");
    assert!(err.is_syntax());
    assert_eq!(err.line(), Some(3));
    assert!(err.to_string().contains("line 3"), "{err}");
}

#[test]
fn reports_truncated_and_empty_input_as_syntax() {
    for text in ["", "{\"service_name\": \"a\"", "not json"] {
        assert!(parse_err(text).is_syntax(), "{text:?}");
    }
}

#[test]
fn range_errors_have_no_position_or_source() {
    use std::error::Error;
    let err = parse_err(r#"{"service_name": "a", "port": 0, "workers": 1}"#);
    assert_eq!((err.line(), err.column()), (None, None));
    assert!(err.source().is_none());
    let json_err = parse_err("{");
    assert!(json_err.source().is_some());
}
