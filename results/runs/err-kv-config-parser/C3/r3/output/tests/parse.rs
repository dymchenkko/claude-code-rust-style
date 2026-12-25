//! Integration tests for `kvconf::parse_config`.

use kvconf::{Config, ParseError, parse_config};

fn err(text: &str) -> ParseError {
    match parse_config(text) {
        Ok(config) => panic!("expected error for {text:?}, got {config:?}"),
        Err(e) => e,
    }
}

#[test]
fn parses_example_document() {
    let text = "# comment\nname = demo\n\n[server]\nhost = 127.0.0.1\nport = 8080\n";
    let config = parse_config(text).unwrap();
    assert_eq!(config.len(), 3);
    assert_eq!(config.get("name"), Some("demo"));
    assert_eq!(config.get("server.host"), Some("127.0.0.1"));
    assert_eq!(config.get("server.port"), Some("8080"));
    assert_eq!(config.get("port"), None);
    assert_eq!(config.get("host"), None);
}

#[test]
fn empty_and_comment_only_text_is_empty_config() {
    for text in ["", "\n\n", "   \n# a\n   # indented comment\n"] {
        let config = parse_config(text).unwrap();
        assert!(config.is_empty());
        assert_eq!(config.len(), 0);
    }
}

#[test]
fn trims_whitespace_around_key_and_value() {
    let config = parse_config("  key   =   some value  \n").unwrap();
    assert_eq!(config.get("key"), Some("some value"));
}

#[test]
fn value_may_be_empty() {
    let config = parse_config("a =\nb =   \n").unwrap();
    assert_eq!(config.get("a"), Some(""));
    assert_eq!(config.get("b"), Some(""));
}

#[test]
fn value_is_rest_of_line_including_equals_and_hash() {
    let config = parse_config("url = a=b=c # not a comment\n").unwrap();
    assert_eq!(config.get("url"), Some("a=b=c # not a comment"));
}

#[test]
fn keys_allow_letters_digits_underscore_dash() {
    let config = parse_config("Ab_9-z = 1\n[my-sec_2]\nk = 2\n").unwrap();
    assert_eq!(config.get("Ab_9-z"), Some("1"));
    assert_eq!(config.get("my-sec_2.k"), Some("2"));
}

#[test]
fn later_section_replaces_earlier_one() {
    let config = parse_config("[a]\nx = 1\n[b]\nx = 2\n").unwrap();
    assert_eq!(config.get("a.x"), Some("1"));
    assert_eq!(config.get("b.x"), Some("2"));
    assert_eq!(config.len(), 2);
}

#[test]
fn same_key_in_different_sections_or_top_level_is_allowed() {
    let config = parse_config("x = 0\n[a]\nx = 1\n").unwrap();
    assert_eq!(config.get("x"), Some("0"));
    assert_eq!(config.get("a.x"), Some("1"));
}

#[test]
fn reopening_section_with_new_key_is_allowed() {
    let config = parse_config("[a]\nx = 1\n[b]\n[a]\ny = 2\n").unwrap();
    assert_eq!(config.len(), 2);
    assert_eq!(config.get("a.y"), Some("2"));
}

#[test]
fn section_header_may_have_surrounding_whitespace() {
    let config = parse_config("  [ srv ]  \nk = v\n").unwrap();
    assert_eq!(config.get("srv.k"), Some("v"));
}

#[test]
fn crlf_line_endings_are_supported() {
    let config = parse_config("a = 1\r\n[s]\r\nb = 2\r\n").unwrap();
    assert_eq!(config.get("a"), Some("1"));
    assert_eq!(config.get("s.b"), Some("2"));
}

#[test]
fn from_str_matches_parse_config() {
    let config: Config = "[s]\nk = v".parse().unwrap();
    assert_eq!(config, parse_config("[s]\nk = v").unwrap());
}

#[test]
fn get_accepts_owned_and_borrowed_keys() {
    let config = parse_config("k = v").unwrap();
    assert_eq!(config.get(String::from("k")), Some("v"));
    assert_eq!(config.get("k"), Some("v"));
}

#[test]
fn duplicate_key_reports_second_occurrence() {
    let e = err("a = 1\n# c\na = 2\n");
    assert!(e.is_duplicate_key());
    assert_eq!(e.line(), 3);
}

#[test]
fn duplicate_key_within_reopened_section() {
    let e = err("[s]\nk = 1\n[t]\n[s]\nk = 2\n");
    assert!(e.is_duplicate_key());
    assert_eq!(e.line(), 5);
}

#[test]
fn dotted_key_cannot_alias_section_key() {
    // `.` is not a key character, so `s.k` cannot collide with `[s] k`.
    let e = err("[s]\nk = 1\n[t]\ns.k = 2\n");
    assert!(e.is_invalid_key());
    assert_eq!(e.line(), 4);
}

#[test]
fn empty_key_is_invalid() {
    let e = err("ok = 1\n = value\n");
    assert!(e.is_invalid_key());
    assert_eq!(e.line(), 2);
}

#[test]
fn key_with_disallowed_characters_is_invalid() {
    for (text, line) in [
        ("a b = 1", 1),
        ("x = 1\ns.k = 1", 2),
        ("ké = 1", 1),
        ("a$ = 1", 1),
    ] {
        let e = err(text);
        assert!(e.is_invalid_key(), "{text:?}: {e}");
        assert_eq!(e.line(), line, "{text:?}");
    }
}

#[test]
fn invalid_section_names() {
    for text in ["[]", "[ ]", "[a b]", "[a.b]"] {
        let e = err(text);
        assert!(e.is_invalid_section(), "{text:?}: {e}");
        assert_eq!(e.line(), 1);
    }
}

#[test]
fn unterminated_section() {
    let e = err("a = 1\n\n[server\nport = 1\n");
    assert!(e.is_unterminated_section());
    assert_eq!(e.line(), 3);
}

#[test]
fn malformed_lines() {
    for (text, line) in [
        ("just text", 1),
        ("a = 1\n\nnot a pair\n", 3),
        ("[s] trailing", 1),
        ("[s]]", 1),
    ] {
        let e = err(text);
        assert!(e.is_malformed_line(), "{text:?}: {e}");
        assert_eq!(e.line(), line, "{text:?}");
    }
}

#[test]
fn exactly_one_kind_is_reported() {
    for text in ["a=1\na=2", " = 1", "[]", "[x", "junk"] {
        let e = err(text);
        let kinds = [
            e.is_duplicate_key(),
            e.is_invalid_key(),
            e.is_invalid_section(),
            e.is_unterminated_section(),
            e.is_malformed_line(),
        ];
        assert_eq!(kinds.iter().filter(|k| **k).count(), 1, "{text:?}");
    }
}

#[test]
fn first_error_wins() {
    let e = err("ok = 1\n[bad\njunk\n");
    assert_eq!(e.line(), 2);
    assert!(e.is_unterminated_section());
}

#[test]
fn display_names_line_and_problem() {
    let message = err("a = 1\na = 2").to_string();
    assert!(message.starts_with("line 2: duplicate key"), "{message}");
}

#[test]
fn error_is_std_error_and_send_sync() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<ParseError>();
}
