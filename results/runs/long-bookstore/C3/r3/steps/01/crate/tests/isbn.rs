//! Tests for ISBN parsing, display and value semantics.

use std::collections::HashSet;

use bookshop::Isbn;

const VALID: &str = "9780306406157";

#[test]
fn parses_plain_digits() {
    let isbn = Isbn::parse(VALID).unwrap();
    assert_eq!(isbn.to_string(), VALID);
}

#[test]
fn accepts_hyphens_in_any_position() {
    for text in [
        "978-0-306-40615-7",
        "978-0306406157",
        "-9780306406157",
        "9780306406157-",
        "9-7-8-0-3-0-6-4-0-6-1-5-7",
        "978--0306406157",
    ] {
        let isbn = Isbn::parse(text).unwrap_or_else(|e| panic!("{text:?} rejected: {e}"));
        assert_eq!(isbn.to_string(), VALID, "input {text:?}");
    }
}

#[test]
fn hyphenated_and_plain_forms_are_equal() {
    assert_eq!(
        Isbn::parse("978-0-306-40615-7").unwrap(),
        Isbn::parse(VALID).unwrap()
    );
}

#[test]
fn accepts_other_known_isbns() {
    for text in ["9780131103627", "978-1-59327-828-1"] {
        assert!(Isbn::parse(text).is_ok(), "{text:?} rejected");
    }
}

#[test]
fn rejects_wrong_length() {
    for (text, digits) in [
        ("", 0),
        ("---", 0),
        ("978030640615", 12),
        ("97803064061570", 14),
    ] {
        let err = Isbn::parse(text).unwrap_err();
        assert!(err.is_wrong_length(), "{text:?}: {err}");
        assert!(!err.is_invalid_char() && !err.is_bad_checksum());
        assert_eq!(err.digit_count(), Some(digits));
    }
}

#[test]
fn rejects_invalid_characters() {
    for (text, ch, position) in [
        ("978 0306406157", ' ', 3),
        ("978030640615X", 'X', 12),
        ("978–0306406157", '–', 3),   // en dash is not a hyphen
        ("97803064061５7", '５', 11), // full-width digit
        ("+9780306406157", '+', 0),
    ] {
        let err = Isbn::parse(text).unwrap_err();
        assert!(err.is_invalid_char(), "{text:?}: {err}");
        assert!(!err.is_wrong_length() && !err.is_bad_checksum());
        assert_eq!(err.invalid_char(), Some((ch, position)), "{text:?}");
    }
}

#[test]
fn invalid_character_is_reported_before_length() {
    assert!(Isbn::parse("12a").unwrap_err().is_invalid_char());
}

#[test]
fn rejects_bad_checksum() {
    let err = Isbn::parse("9780306406158").unwrap_err();
    assert!(err.is_bad_checksum(), "{err}");
    assert!(!err.is_wrong_length() && !err.is_invalid_char());
    assert_eq!(err.invalid_char(), None);
    assert_eq!(err.digit_count(), None);
}

#[test]
fn any_single_digit_change_breaks_checksum() {
    let digits: Vec<u8> = VALID.bytes().collect();
    for pos in 0..digits.len() {
        for replacement in b'0'..=b'9' {
            if replacement == digits[pos] {
                continue;
            }
            let mut changed = digits.clone();
            changed[pos] = replacement;
            let text = String::from_utf8(changed).unwrap();
            assert!(
                Isbn::parse(&text).unwrap_err().is_bad_checksum(),
                "{text:?} should fail the checksum"
            );
        }
    }
}

#[test]
fn from_str_matches_parse() {
    let parsed: Isbn = "978-0-306-40615-7".parse().unwrap();
    assert_eq!(parsed, Isbn::parse(VALID).unwrap());
    "bogus".parse::<Isbn>().unwrap_err();
}

#[test]
fn copies_and_hashes_by_value() {
    let a = Isbn::parse("978-0-306-40615-7").unwrap();
    let b = a;
    let mut set = HashSet::new();
    assert!(set.insert(a));
    assert!(!set.insert(b));
    assert!(set.insert(Isbn::parse("9780131103627").unwrap()));
}

#[test]
fn error_messages_describe_the_problem() {
    assert!(
        Isbn::parse("123")
            .unwrap_err()
            .to_string()
            .contains("found 3")
    );
    assert!(Isbn::parse("978x").unwrap_err().to_string().contains("'x'"));
    assert!(
        Isbn::parse("9780306406158")
            .unwrap_err()
            .to_string()
            .contains("checksum")
    );
}
