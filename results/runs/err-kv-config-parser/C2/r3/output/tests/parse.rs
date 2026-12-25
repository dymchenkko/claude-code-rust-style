//! Integration tests for `kvconf::parse_config`.

use kvconf::{Config, ParseError, parse_config};

fn err(text: &str) -> ParseError {
    parse_config(text).expect_err("expected a parse error")
}

#[test]
fn parses_example() {
    let text = "# comment\nname = demo\n\n[server]\nhost = 127.0.0.1\nport = 8080\n";
    let config = parse_config(text).unwrap();
    assert_eq!(config.len(), 3);
    assert_eq!(config.get("name"), Some("demo"));
    assert_eq!(config.get("server.host"), Some("127.0.0.1"));
    assert_eq!(config.get("server.port"), Some("8080"));
    assert_eq!(config.get("port"), None);
}

#[test]
fn empty_input() {
    let config = parse_config("").unwrap();
    assert!(config.is_empty());
    assert_eq!(config.len(), 0);
    assert_eq!(parse_config("\n  \n\t# only comments\n").unwrap().len(), 0);
}

#[test]
fn trims_and_keeps_rest_of_line() {
    let config = parse_config("  key   =   a = b # not a comment  \nempty =\n").unwrap();
    assert_eq!(config.get("key"), Some("a = b # not a comment"));
    assert_eq!(config.get("empty"), Some(""));
}

#[test]
fn indented_comment_and_crlf() {
    let config = parse_config("   # hi\r\na = 1\r\n[s]\r\nb = 2\r\n").unwrap();
    assert_eq!(config.get("a"), Some("1"));
    assert_eq!(config.get("s.b"), Some("2"));
}

#[test]
fn same_key_in_different_sections() {
    let config = parse_config("k = 0\n[a]\nk = 1\n[b]\nk = 2\n").unwrap();
    assert_eq!(config.len(), 3);
    assert_eq!(config.get("k"), Some("0"));
    assert_eq!(config.get("a.k"), Some("1"));
    assert_eq!(config.get("b.k"), Some("2"));
}

#[test]
fn reopened_section_is_allowed_without_duplicates() {
    let config = parse_config("[a]\nx = 1\n[b]\n[a]\ny = 2\n").unwrap();
    assert_eq!(config.get("a.x"), Some("1"));
    assert_eq!(config.get("a.y"), Some("2"));
}

#[test]
fn key_charset() {
    let config = parse_config("Ab-9_z = ok\n").unwrap();
    assert_eq!(config.get("Ab-9_z"), Some("ok"));
}

#[test]
fn duplicate_key() {
    let e = err("a = 1\nb = 2\na = 3\n");
    assert!(e.is_duplicate_key());
    assert_eq!(e.line(), 3);

    let e = err("[s]\nk = 1\n[t]\n[s]\nk = 2\n");
    assert!(e.is_duplicate_key());
    assert_eq!(e.line(), 5);
}

#[test]
fn malformed_line() {
    let e = err("a = 1\njust some text\n");
    assert!(e.is_malformed_line());
    assert_eq!(e.line(), 2);

    let e = err("[server] extra\n");
    assert!(e.is_malformed_line());
    assert_eq!(e.line(), 1);
}

#[test]
fn invalid_key() {
    for text in [
        "= value",
        "  = value",
        "a b = 1",
        "a.b = 1",
        "ключ = 1",
        "a/b=1",
    ] {
        let e = err(&format!("# c\n{text}\n"));
        assert!(e.is_invalid_key(), "{text:?}: {e}");
        assert_eq!(e.line(), 2, "{text:?}");
    }
}

#[test]
fn invalid_section_name() {
    for text in ["[]", "[ ]", "[a b]", "[a.b]"] {
        let e = err(text);
        assert!(e.is_invalid_section_name(), "{text:?}: {e}");
        assert_eq!(e.line(), 1);
    }
}

#[test]
fn unterminated_section() {
    let e = err("a = 1\n\n[server\nport = 1\n");
    assert!(e.is_unterminated_section());
    assert_eq!(e.line(), 3);
    assert!(!e.is_malformed_line());
}

#[test]
fn reports_first_error() {
    let e = err("ok = 1\nbad\n[unterminated\n");
    assert_eq!(e.line(), 2);
    assert!(e.is_malformed_line());
}

#[test]
fn display_mentions_line() {
    let e = err("a = 1\na = 2\n");
    let msg = e.to_string();
    assert!(msg.starts_with("line 2:"), "{msg}");
    assert!(msg.contains("duplicate"), "{msg}");
    assert!(format!("{e:?}").contains("DuplicateKey"));
}

#[test]
fn from_str() {
    let config: Config = "x = 1".parse().unwrap();
    assert_eq!(config.get("x"), Some("1"));
    assert!("x".parse::<Config>().unwrap_err().is_malformed_line());
}

#[test]
fn error_boxes_as_std_error() {
    fn load() -> Result<Config, Box<dyn std::error::Error + Send + Sync>> {
        Ok(parse_config("[x")?)
    }
    assert!(load().unwrap_err().to_string().contains("line 1"));
}
