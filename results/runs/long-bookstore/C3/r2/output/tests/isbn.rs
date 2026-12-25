//! Tests for ISBN parsing.

use std::collections::HashSet;

use bookshop::Isbn;

#[test]
fn parses_plain_digits() {
    let isbn = Isbn::parse("9780306406157").unwrap();
    assert_eq!(isbn.to_string(), "9780306406157");
}

#[test]
fn hyphens_anywhere_are_ignored() {
    let plain = Isbn::parse("9780306406157").unwrap();
    for text in [
        "978-0-306-40615-7",
        "-9780306406157-",
        "9--7-8-0-3-0-6-4-0-6-1-5-7",
        "978030640615-7",
    ] {
        let isbn = Isbn::parse(text).unwrap();
        assert_eq!(isbn, plain, "{text}");
        assert_eq!(isbn.to_string(), "9780306406157", "{text}");
    }
}

#[test]
fn rejects_wrong_length() {
    for (text, count) in [
        ("", 0),
        ("---", 0),
        ("978030640615", 12),
        ("97803064061570", 14),
    ] {
        let err = Isbn::parse(text).unwrap_err();
        assert!(err.is_invalid_length(), "{text}");
        assert!(!err.is_invalid_char() && !err.is_invalid_checksum());
        assert_eq!(err.digit_count(), Some(count), "{text}");
    }
}

#[test]
fn rejects_invalid_characters() {
    for (text, ch, index) in [
        ("978 0306406157", ' ', 3),
        ("978030640615X", 'X', 12),
        (" 9780306406157", ' ', 0),
        ("978٠306406157", '٠', 3), // Arabic-Indic zero is not an ASCII digit
        ("978–0306406157", '–', 3), // en dash is not a hyphen
    ] {
        let err = Isbn::parse(text).unwrap_err();
        assert!(err.is_invalid_char(), "{text}");
        assert!(!err.is_invalid_length() && !err.is_invalid_checksum());
        assert_eq!(err.invalid_char(), Some((ch, index)), "{text}");
    }
}

#[test]
fn invalid_character_is_reported_before_length() {
    let err = Isbn::parse("97x").unwrap_err();
    assert!(err.is_invalid_char());
}

#[test]
fn rejects_bad_checksum() {
    for text in ["9780306406158", "978-0-306-40615-0", "9780306406175"] {
        let err = Isbn::parse(text).unwrap_err();
        assert!(err.is_invalid_checksum(), "{text}");
        assert!(!err.is_invalid_length() && !err.is_invalid_char());
    }
}

#[test]
fn every_single_digit_change_breaks_checksum() {
    let valid = b"9780306406157";
    for pos in 0..valid.len() {
        for d in b'0'..=b'9' {
            if d == valid[pos] {
                continue;
            }
            let mut text = *valid;
            text[pos] = d;
            let text = std::str::from_utf8(&text).unwrap();
            assert!(
                Isbn::parse(text).unwrap_err().is_invalid_checksum(),
                "{text}"
            );
        }
    }
}

#[test]
fn accepts_other_known_isbns() {
    for text in ["978-1-86197-271-2", "9780140449136", "979-10-90636-07-1"] {
        Isbn::parse(text).unwrap();
    }
}

#[test]
fn error_messages_describe_the_problem() {
    assert!(
        Isbn::parse("123")
            .unwrap_err()
            .to_string()
            .contains("found 3")
    );
    assert!(Isbn::parse("12a").unwrap_err().to_string().contains("'a'"));
    assert!(
        Isbn::parse("9780306406158")
            .unwrap_err()
            .to_string()
            .contains("checksum")
    );
}

#[test]
fn equal_isbns_hash_equal() {
    let set: HashSet<Isbn> = ["978-0-306-40615-7", "9780306406157", "9781861972712"]
        .into_iter()
        .map(|t| Isbn::parse(t).unwrap())
        .collect();
    assert_eq!(set.len(), 2);
}

#[test]
fn ordering_follows_numeric_value() {
    let low = Isbn::parse("9780306406157").unwrap();
    let high = Isbn::parse("9781861972712").unwrap();
    assert!(low < high);
}

#[test]
fn from_str_matches_parse() {
    let a: Isbn = "978-0-306-40615-7".parse().unwrap();
    assert_eq!(a, Isbn::parse("9780306406157").unwrap());
    "bad".parse::<Isbn>().unwrap_err();
}

#[test]
fn debug_shows_digits() {
    let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
    assert_eq!(format!("{isbn:?}"), r#"Isbn("9780306406157")"#);
}
