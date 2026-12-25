#[macro_use]
mod support;

use kvconf::parse_config;

const SAMPLE: &str = "# comment\nname = demo\n\n[server]\nhost = 127.0.0.1\n  port=8080  \nempty =\n\n[db]\nport = 5432\n";

#[test]
fn parses_sections_and_keys() {
    let cfg = v!(parse_config(SAMPLE));
    assert_eq!(cfg.get("name"), Some("demo"));
    assert_eq!(cfg.get("server.host"), Some("127.0.0.1"));
    assert_eq!(cfg.get("server.port"), Some("8080"));
    assert_eq!(cfg.get("server.empty"), Some(""));
    assert_eq!(cfg.get("db.port"), Some("5432"));
    assert_eq!(cfg.get("port"), None);
    assert_eq!(cfg.len(), 5);
}

#[test]
fn empty_text_is_an_empty_config() {
    let cfg = v!(parse_config(""));
    assert_eq!(cfg.len(), 0);
    let cfg = v!(parse_config("# only a comment\n\n"));
    assert_eq!(cfg.len(), 0);
}

#[test]
fn accepts_owned_string_by_reference() {
    let text = String::from("a = 1\n");
    let cfg = v!(parse_config(&text));
    let key = String::from("a");
    assert_eq!(cfg.get(&key), Some("1"));
}

#[test]
fn rejects_invalid_text() {
    for bad in [
        "a = 1\na = 2\n",
        "[s]\nk = 1\n[s]\nk = 2\n",
        "just words\n",
        " = value\n",
        "bad key = 1\n",
        "[unterminated\n",
        "[]\n",
        "k.x = 1\n",
    ] {
        assert!(failed!(parse_config(bad)), "expected failure for {bad:?}");
    }
}
