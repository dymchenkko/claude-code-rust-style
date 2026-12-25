//! Integration tests for `kvconf::parse_config`.

use kvconf::{Config, ParseError, parse_config};

fn err(text: &str) -> ParseError {
    parse_config(text).expect_err("text should be rejected")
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
fn empty_and_comment_only_input_yields_empty_config() {
    for text in ["", "\n\n", "   \n# x\n   # indented comment\n"] {
        let config = parse_config(text).unwrap();
        assert!(config.is_empty());
        assert_eq!(config.len(), 0);
    }
}

#[test]
fn trims_key_and_value_and_keeps_inner_spaces() {
    let config = parse_config("  greeting   =   hello  world  \n").unwrap();
    assert_eq!(config.get("greeting"), Some("hello  world"));
}

#[test]
fn value_may_be_empty() {
    let config = parse_config("a =\nb =    \n").unwrap();
    assert_eq!(config.get("a"), Some(""));
    assert_eq!(config.get("b"), Some(""));
}

#[test]
fn value_is_rest_of_line_including_equals_and_hash() {
    let config = parse_config("url = a=b # not a comment\n").unwrap();
    assert_eq!(config.get("url"), Some("a=b # not a comment"));
}

#[test]
fn key_allows_letters_digits_underscore_dash() {
    let config = parse_config("Ab_9-z = 1\n").unwrap();
    assert_eq!(config.get("Ab_9-z"), Some("1"));
}

#[test]
fn later_section_replaces_earlier_one() {
    let config = parse_config("[a]\nk = 1\n[b]\nk = 2\n").unwrap();
    assert_eq!(config.get("a.k"), Some("1"));
    assert_eq!(config.get("b.k"), Some("2"));
}

#[test]
fn reopening_a_section_with_new_keys_is_allowed() {
    let config = parse_config("[a]\nx = 1\n[b]\n[a]\ny = 2\n").unwrap();
    assert_eq!(config.len(), 2);
    assert_eq!(config.get("a.y"), Some("2"));
}

#[test]
fn same_key_in_different_scopes_is_not_a_duplicate() {
    let config = parse_config("k = 0\n[s]\nk = 1\n").unwrap();
    assert_eq!(config.get("k"), Some("0"));
    assert_eq!(config.get("s.k"), Some("1"));
}

#[test]
fn section_header_tolerates_inner_whitespace() {
    let config = parse_config("  [ srv ]  \nk = v\n").unwrap();
    assert_eq!(config.get("srv.k"), Some("v"));
}

#[test]
fn accepts_crlf_line_endings() {
    let config = parse_config("a = 1\r\n[s]\r\nb = 2\r\n").unwrap();
    assert_eq!(config.get("a"), Some("1"));
    assert_eq!(config.get("s.b"), Some("2"));
}

#[test]
fn from_str_matches_parse_config() {
    let text = "a = 1\n[s]\nb = 2\n";
    let parsed: Config = text.parse().unwrap();
    assert_eq!(parsed, parse_config(text).unwrap());
}

#[test]
fn iter_yields_all_pairs_sorted_by_key() {
    let config = parse_config("z = 1\n[a]\nm = 2\n").unwrap();
    let pairs: Vec<_> = config.iter().collect();
    assert_eq!(pairs, [("a.m", "2"), ("z", "1")]);
}

#[test]
fn duplicate_key_reports_second_occurrence() {
    let e = err("a = 1\n\na = 2\n");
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
fn line_without_equals_is_malformed() {
    let e = err("ok = 1\njust some words\n");
    assert!(e.is_malformed_line());
    assert_eq!(e.line(), 2);
}

#[test]
fn trailing_text_after_section_is_malformed() {
    let e = err("[s] extra\n");
    assert!(e.is_malformed_line());
    assert_eq!(e.line(), 1);
}

#[test]
fn empty_key_is_invalid() {
    let e = err("# c\n = value\n");
    assert!(e.is_invalid_key());
    assert_eq!(e.line(), 2);
}

#[test]
fn key_with_disallowed_characters_is_invalid() {
    for text in ["my key = 1", "a.b = 1", "ключ = 1", "k$ = 1"] {
        let e = err(text);
        assert!(e.is_invalid_key(), "{text:?} should be an invalid key");
        assert_eq!(e.line(), 1);
    }
}

#[test]
fn invalid_or_empty_section_name_is_invalid_key() {
    for text in ["[]", "[  ]", "[a b]", "[a.b]"] {
        let e = err(text);
        assert!(e.is_invalid_key(), "{text:?} should be an invalid key");
    }
}

#[test]
fn unterminated_section_is_reported() {
    let e = err("a = 1\n[server\nport = 1\n");
    assert!(e.is_unterminated_section());
    assert_eq!(e.line(), 2);
}

#[test]
fn error_kinds_are_mutually_exclusive() {
    let errors = [err("a=1\na=2"), err("x"), err("=1"), err("[s")];
    for e in &errors {
        let flags = [
            e.is_duplicate_key(),
            e.is_malformed_line(),
            e.is_invalid_key(),
            e.is_unterminated_section(),
        ];
        assert_eq!(flags.iter().filter(|f| **f).count(), 1, "{e}");
    }
}

#[test]
fn first_error_wins() {
    let e = err("good = 1\nbad line\n[unterminated\n");
    assert!(e.is_malformed_line());
    assert_eq!(e.line(), 2);
}

#[test]
fn display_mentions_line_number() {
    let e = err("a = 1\n\n\n[oops\n");
    assert!(e.to_string().starts_with("line 4:"), "{e}");
}

#[test]
fn types_are_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Config>();
    assert_send_sync::<ParseError>();
}
