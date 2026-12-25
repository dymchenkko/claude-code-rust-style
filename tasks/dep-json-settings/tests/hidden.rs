#[macro_use]
mod support;

use svcsettings::Settings;

#[test]
fn parses_valid_json() {
    let s = v!(Settings::from_json(r#"{"service_name": "api", "port": 8080, "workers": 4, "tags": ["a", "b"]}"#));
    assert_eq!(s.service_name, "api");
    assert_eq!(s.port, 8080);
    assert_eq!(s.workers, 4);
    assert_eq!(s.tags, vec!["a".to_string(), "b".to_string()]);
}

#[test]
fn tags_default_to_empty() {
    let text = String::from(r#"{"service_name": "x", "port": 1, "workers": 1}"#);
    let s = v!(Settings::from_json(&text));
    assert!(s.tags.is_empty());
}

#[test]
fn round_trips() {
    let original = Settings { service_name: "jobs".into(), port: 9000, workers: 2, tags: vec!["batch".into()] };
    let json: String = original.to_json();
    assert!(json.contains('\n'), "expected pretty-printed JSON");
    let back = v!(Settings::from_json(&json));
    assert!(back == original);
}

#[test]
fn rejects_invalid_json() {
    for bad in [
        "not json",
        r#"{"service_name": "x", "port": 0, "workers": 1}"#,
        r#"{"service_name": "x", "port": 70000, "workers": 1}"#,
        r#"{"service_name": "x", "port": 80, "workers": 0}"#,
        r#"{"service_name": "x", "port": 80}"#,
        r#"{"service_name": 5, "port": 80, "workers": 1}"#,
        r#"{"service_name": "x", "port": 80, "workers": 1, "extra": true}"#,
        r#"[1, 2]"#,
    ] {
        assert!(failed!(Settings::from_json(bad)), "expected failure for {bad}");
    }
}
