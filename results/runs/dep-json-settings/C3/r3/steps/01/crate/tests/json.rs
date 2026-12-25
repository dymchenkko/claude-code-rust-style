use svcsettings::{ParseError, Settings};

fn parse_err(text: &str) -> ParseError {
    Settings::from_json(text).expect_err("input should be rejected")
}

fn sample() -> Settings {
    Settings {
        service_name: "billing \"eu\" \u{e9}\n".to_owned(),
        port: 65535,
        workers: u32::MAX,
        tags: vec!["a".to_owned(), String::new(), "c,d".to_owned()],
    }
}

#[test]
fn parses_all_fields() {
    let s = Settings::from_json(
        r#"{"service_name": "billing", "port": 8080, "workers": 4, "tags": ["eu", "prod"]}"#,
    )
    .unwrap();
    assert_eq!(
        s,
        Settings {
            service_name: "billing".to_owned(),
            port: 8080,
            workers: 4,
            tags: vec!["eu".to_owned(), "prod".to_owned()],
        }
    );
}

#[test]
fn tags_default_to_empty() {
    let s = Settings::from_json(r#"{"service_name": "x", "port": 1, "workers": 1}"#).unwrap();
    assert!(s.tags.is_empty());
}

#[test]
fn accepts_range_boundaries() {
    let s = Settings::from_json(r#"{"service_name": "x", "port": 65535, "workers": 4294967295}"#)
        .unwrap();
    assert_eq!((s.port, s.workers), (65535, u32::MAX));
}

#[test]
fn round_trips() {
    let s = sample();
    assert_eq!(Settings::from_json(s.to_json()).unwrap(), s);

    let minimal = Settings {
        tags: Vec::new(),
        ..sample()
    };
    assert_eq!(Settings::from_json(minimal.to_json()).unwrap(), minimal);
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
        "expected indentation: {text}"
    );
}

#[test]
fn rejects_out_of_range_port() {
    for port in ["0", "-1", "65536", "99999999999"] {
        let text = format!(r#"{{"service_name": "x", "port": {port}, "workers": 1}}"#);
        let err = parse_err(&text);
        assert_eq!(err.field(), Some("port"), "port {port}");
        let msg = err.to_string();
        assert!(msg.contains("port") && msg.contains(port), "{msg}");
    }
}

#[test]
fn rejects_out_of_range_workers() {
    for workers in ["0", "-5", "4294967296"] {
        let text = format!(r#"{{"service_name": "x", "port": 80, "workers": {workers}}}"#);
        let err = parse_err(&text);
        assert_eq!(err.field(), Some("workers"), "workers {workers}");
        assert!(err.to_string().contains(workers), "{err}");
    }
}

#[test]
fn rejects_missing_required_fields() {
    for (field, text) in [
        ("service_name", r#"{"port": 80, "workers": 1}"#),
        ("port", r#"{"service_name": "x", "workers": 1}"#),
        ("workers", r#"{"service_name": "x", "port": 80}"#),
    ] {
        let msg = parse_err(text).to_string();
        assert!(
            msg.contains("missing field") && msg.contains(field),
            "{msg}"
        );
    }
}

#[test]
fn rejects_unknown_field() {
    let err = parse_err(r#"{"service_name": "x", "port": 80, "workers": 1, "debug": true}"#);
    let msg = err.to_string();
    assert!(
        msg.contains("unknown field") && msg.contains("debug"),
        "{msg}"
    );
    assert!(!err.is_syntax());
}

#[test]
fn rejects_duplicate_field() {
    let msg =
        parse_err(r#"{"service_name": "x", "port": 80, "port": 81, "workers": 1}"#).to_string();
    assert!(
        msg.contains("duplicate field") && msg.contains("port"),
        "{msg}"
    );
}

#[test]
fn rejects_wrong_types() {
    for text in [
        r#"{"service_name": 5, "port": 80, "workers": 1}"#,
        r#"{"service_name": "x", "port": "80", "workers": 1}"#,
        r#"{"service_name": "x", "port": 80.5, "workers": 1}"#,
        r#"{"service_name": "x", "port": 80, "workers": true}"#,
        r#"{"service_name": "x", "port": 80, "workers": 1, "tags": "eu"}"#,
        r#"{"service_name": "x", "port": 80, "workers": 1, "tags": [1]}"#,
        r#"{"service_name": "x", "port": 80, "workers": 1, "tags": null}"#,
        r#"["x", 80, 1]"#,
        r#"  ["x", 80, 1, []]"#,
        "null",
    ] {
        let err = parse_err(text);
        assert!(err.to_string().contains("invalid type"), "{text}: {err}");
        assert_eq!(err.field(), None);
    }
}

#[test]
fn rejects_malformed_json_with_location() {
    for text in [
        "",
        "{",
        r#"{"service_name": "x",}"#,
        "{\n  \"port\": 80 oops\n}",
    ] {
        let err = parse_err(text);
        assert!(err.is_syntax(), "{text:?}: {err}");
        assert!(err.line().is_some() && err.column().is_some());
    }
    let err = parse_err("{\n  \"port\": 80 oops\n}");
    assert_eq!(err.line(), Some(2));
    assert!(err.to_string().contains("line 2"), "{err}");
}

#[test]
fn rejects_trailing_content() {
    let err = parse_err(r#"{"service_name": "x", "port": 80, "workers": 1} {}"#);
    assert!(err.to_string().contains("trailing"), "{err}");
}

#[test]
fn error_is_send_sync_error() {
    fn check<T: std::error::Error + Send + Sync + 'static>() {}
    check::<ParseError>();
}
