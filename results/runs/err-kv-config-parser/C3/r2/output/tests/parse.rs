//! Integration tests for `kvconf::parse_config`.

use kvconf::{ParseError, parse_config};

fn err(text: &str) -> ParseError {
    match parse_config(text) {
        Ok(config) => panic!("expected an error for {text:?}, got {config:?}"),
        Err(e) => e,
    }
}

#[test]
fn parses_example_document() {
    let config =
        parse_config("# comment\nname = demo\n\n[server]\nhost = 127.0.0.1\nport = 8080\n")
            .unwrap();

    assert_eq!(config.len(), 3);
    assert_eq!(config.get("name"), Some("demo"));
    assert_eq!(config.get("server.host"), Some("127.0.0.1"));
    assert_eq!(config.get("server.port"), Some("8080"));
    assert_eq!(config.get("port"), None);
    assert_eq!(config.get("host"), None);
}

#[test]
fn empty_and_comment_only_input_yields_empty_config() {
    for text in ["", "\n\n", "   \n# just a comment\n   # indented comment\n"] {
        let config = parse_config(text).unwrap();
        assert!(config.is_empty());
        assert_eq!(config.len(), 0);
    }
}

#[test]
fn trims_key_and_value_and_allows_empty_value() {
    let config = parse_config("   key   =   some value  \nempty =\nalso_empty=   ").unwrap();

    assert_eq!(config.get("key"), Some("some value"));
    assert_eq!(config.get("empty"), Some(""));
    assert_eq!(config.get("also_empty"), Some(""));
}

#[test]
fn value_is_rest_of_line_including_equals_and_hash() {
    let config = parse_config("url = a=b # not a comment").unwrap();
    assert_eq!(config.get("url"), Some("a=b # not a comment"));
}

#[test]
fn key_charset_accepts_letters_digits_underscore_dash() {
    let config = parse_config("Az09_- = x\n[Sec_1-a]\nk = y").unwrap();
    assert_eq!(config.get("Az09_-"), Some("x"));
    assert_eq!(config.get("Sec_1-a.k"), Some("y"));
}

#[test]
fn handles_crlf_line_endings() {
    let config = parse_config("a = 1\r\n[s]\r\nb = 2\r\n").unwrap();
    assert_eq!(config.get("a"), Some("1"));
    assert_eq!(config.get("s.b"), Some("2"));
}

#[test]
fn section_whitespace_is_trimmed() {
    let config = parse_config("  [ server ]  \nport = 1").unwrap();
    assert_eq!(config.get("server.port"), Some("1"));
}

#[test]
fn same_key_in_different_scopes_is_distinct() {
    let config = parse_config("port = 1\n[a]\nport = 2\n[b]\nport = 3").unwrap();
    assert_eq!(config.len(), 3);
    assert_eq!(config.get("port"), Some("1"));
    assert_eq!(config.get("a.port"), Some("2"));
    assert_eq!(config.get("b.port"), Some("3"));
}

#[test]
fn reopening_a_section_adds_keys() {
    let config = parse_config("[a]\nx = 1\n[b]\ny = 2\n[a]\nz = 3").unwrap();
    assert_eq!(config.get("a.x"), Some("1"));
    assert_eq!(config.get("a.z"), Some("3"));
}

#[test]
fn get_accepts_owned_and_borrowed_keys() {
    let config = parse_config("k = v").unwrap();
    assert_eq!(config.get(String::from("k")), Some("v"));
    assert_eq!(config.get("k"), Some("v"));
}

#[test]
fn duplicate_key_is_reported_on_second_occurrence() {
    let e = err("a = 1\n\nb = 2\na = 3\n");
    assert_eq!(e.line(), 4);
    assert!(e.is_duplicate_key());
}

#[test]
fn duplicate_key_across_reopened_section() {
    let e = err("[s]\nk = 1\n[t]\n[s]\nk = 2");
    assert_eq!(e.line(), 5);
    assert!(e.is_duplicate_key());
}

#[test]
fn malformed_lines() {
    for (text, line) in [
        ("just some words", 1),
        ("a = 1\n\nnot a pair", 3),
        ("[s] trailing", 1),
        ("]", 1),
    ] {
        let e = err(text);
        assert_eq!(e.line(), line, "{text:?}");
        assert!(e.is_malformed_line(), "{text:?}: {e}");
    }
}

#[test]
fn invalid_keys() {
    for text in [
        "= value",
        "   = value",
        "a b = c",
        "a.b = c",
        "ключ = c",
        "a$ = c",
        "[]",
        "[  ]",
        "[a b]",
        "[a.b]",
    ] {
        let e = err(text);
        assert_eq!(e.line(), 1, "{text:?}");
        assert!(e.is_invalid_key(), "{text:?}: {e}");
    }
}

#[test]
fn unterminated_section() {
    let e = err("# header\n[server\nport = 1");
    assert_eq!(e.line(), 2);
    assert!(e.is_unterminated_section());
}

#[test]
fn exactly_one_kind_matches() {
    for text in ["a=1\na=2", "x", "[x", "%=1"] {
        let e = err(text);
        let kinds = [
            e.is_duplicate_key(),
            e.is_invalid_key(),
            e.is_unterminated_section(),
            e.is_malformed_line(),
        ];
        assert_eq!(kinds.iter().filter(|&&k| k).count(), 1, "{text:?}");
    }
}

#[test]
fn first_error_wins() {
    let e = err("ok = 1\nbad line\n[unterminated\n");
    assert_eq!(e.line(), 2);
    assert!(e.is_malformed_line());
}

#[test]
fn display_mentions_line_number() {
    let e = err("a = 1\n\n\n[oops");
    let rendered = e.to_string();
    assert!(rendered.starts_with("line 4: "), "{rendered}");
}

#[test]
fn error_works_as_boxed_std_error() {
    fn load() -> Result<kvconf::Config, Box<dyn std::error::Error + Send + Sync>> {
        Ok(parse_config("[x")?)
    }
    assert!(load().is_err());
}
