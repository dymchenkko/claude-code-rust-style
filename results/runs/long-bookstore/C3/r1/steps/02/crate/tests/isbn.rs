//! Tests for ISBN parsing.

use std::collections::HashSet;

use bookshop::Isbn;

#[test]
fn parses_plain_digits() {
    let isbn = Isbn::parse("9780306406157").unwrap();
    assert_eq!(isbn.to_string(), "9780306406157");
}

#[test]
fn parses_hyphens_in_any_position() {
    for text in [
        "978-0-306-40615-7",
        "978-0306406157",
        "-9780306406157-",
        "9--7-8-0-3-0-6-4-0-6-1-5-7",
    ] {
        let isbn = Isbn::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(isbn.to_string(), "9780306406157", "{text}");
    }
}

#[test]
fn accepts_other_real_isbns() {
    for text in ["9780262033848", "978-0-13-110362-7", "978-1-59327-828-1"] {
        assert!(Isbn::parse(text).is_ok(), "{text}");
    }
}

#[test]
fn from_str_matches_parse() {
    let parsed: Isbn = "978-0-306-40615-7".parse().unwrap();
    assert_eq!(parsed, Isbn::parse("9780306406157").unwrap());
}

#[test]
fn rejects_bad_checksum() {
    let err = Isbn::parse("9780306406158").unwrap_err();
    assert!(err.is_checksum());
    assert!(!err.is_length());
    assert!(!err.is_invalid_char());
}

#[test]
fn every_wrong_check_digit_is_rejected() {
    for last in (0..=9).filter(|&d| d != 7) {
        let text = format!("978030640615{last}");
        assert!(Isbn::parse(&text).unwrap_err().is_checksum(), "{text}");
    }
}

#[test]
fn swapped_adjacent_digits_are_rejected() {
    // 0 and 3 swapped: weights differ, so the checksum changes.
    assert!(Isbn::parse("9783006406157").unwrap_err().is_checksum());
}

#[test]
fn rejects_wrong_length() {
    for (text, found) in [
        ("", 0),
        ("---", 0),
        ("978030640615", 12),
        ("97803064061570", 14),
        ("978-0-306-40615", 12),
    ] {
        let err = Isbn::parse(text).unwrap_err();
        assert!(err.is_length(), "{text:?}");
        assert_eq!(err.digit_count(), Some(found), "{text:?}");
    }
}

#[test]
fn rejects_invalid_characters() {
    for (text, ch, position) in [
        ("978030640615X", 'X', 12),
        ("978 0 306 40615 7", ' ', 3),
        ("978_0306406157", '_', 3),
        ("abc", 'a', 0),
        // Non-ASCII digits are not accepted.
        ("97803064061٥7", '٥', 11),
    ] {
        let err = Isbn::parse(text).unwrap_err();
        assert!(err.is_invalid_char(), "{text:?}");
        assert_eq!(err.invalid_char(), Some((ch, position)), "{text:?}");
    }
}

#[test]
fn error_messages_are_descriptive() {
    let msg = Isbn::parse("12").unwrap_err().to_string();
    assert!(msg.contains("13") && msg.contains('2'), "{msg}");

    let msg = Isbn::parse("97803064X").unwrap_err().to_string();
    assert!(msg.contains("'X'"), "{msg}");

    let msg = Isbn::parse("9780306406158").unwrap_err().to_string();
    assert!(msg.contains("check digit"), "{msg}");
}

#[test]
fn equality_and_hashing_ignore_hyphenation() {
    let a = Isbn::parse("978-0-306-40615-7").unwrap();
    let b = Isbn::parse("9780306406157").unwrap();
    let c = Isbn::parse("9780262033848").unwrap();

    assert_eq!(a, b);
    assert_ne!(a, c);

    let set: HashSet<Isbn> = [a, b, c].into_iter().collect();
    assert_eq!(set.len(), 2);
}

#[test]
fn ordering_follows_digits() {
    let low = Isbn::parse("9780262033848").unwrap();
    let high = Isbn::parse("9780306406157").unwrap();
    assert!(low < high);
}
