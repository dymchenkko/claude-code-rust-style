use std::collections::HashSet;

use bookshop::{Isbn, IsbnError};

#[test]
fn parses_plain_digits() {
    let isbn = Isbn::parse("9780306406157").unwrap();
    assert_eq!(isbn.to_string(), "9780306406157");
}

#[test]
fn parses_with_hyphens_anywhere() {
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
fn hyphenation_does_not_affect_equality_or_hash() {
    let a = Isbn::parse("978-0-306-40615-7").unwrap();
    let b = Isbn::parse("9780306406157").unwrap();
    assert_eq!(a, b);
    let set: HashSet<Isbn> = [a.clone(), b].into_iter().collect();
    assert_eq!(set.len(), 1);
    assert_ne!(a, Isbn::parse("9780140449136").unwrap());
}

#[test]
fn from_str_works() {
    let isbn: Isbn = "978-0-306-40615-7".parse().unwrap();
    assert_eq!(isbn, Isbn::parse("9780306406157").unwrap());
}

#[test]
fn rejects_wrong_length() {
    assert_eq!(Isbn::parse(""), Err(IsbnError::WrongLength { digits: 0 }));
    assert_eq!(
        Isbn::parse("---"),
        Err(IsbnError::WrongLength { digits: 0 })
    );
    assert_eq!(
        Isbn::parse("978030640615"),
        Err(IsbnError::WrongLength { digits: 12 })
    );
    assert_eq!(
        Isbn::parse("97803064061570"),
        Err(IsbnError::WrongLength { digits: 14 })
    );
    // An ISBN-10 is not accepted.
    assert_eq!(
        Isbn::parse("0-306-40615-2"),
        Err(IsbnError::WrongLength { digits: 10 })
    );
}

#[test]
fn rejects_invalid_characters() {
    assert_eq!(
        Isbn::parse("978030640615X"),
        Err(IsbnError::InvalidCharacter {
            character: 'X',
            position: 12
        })
    );
    assert_eq!(
        Isbn::parse("978 0306406157"),
        Err(IsbnError::InvalidCharacter {
            character: ' ',
            position: 3
        })
    );
    // Non-ASCII digits are not digits for ISBN purposes.
    assert!(matches!(
        Isbn::parse("٩780306406157"),
        Err(IsbnError::InvalidCharacter {
            character: '٩',
            position: 0
        })
    ));
}

#[test]
fn rejects_bad_checksum() {
    assert_eq!(Isbn::parse("9780306406158"), Err(IsbnError::BadChecksum));
    assert_eq!(
        Isbn::parse("978-0-306-40615-0"),
        Err(IsbnError::BadChecksum)
    );
    // Swapping two adjacent digits changes the weighted sum.
    assert_eq!(Isbn::parse("9780306406517"), Err(IsbnError::BadChecksum));
}

#[test]
fn accepts_other_valid_isbns() {
    for text in [
        "9780140449136",
        "9781492052593",
        "9790000000001",
        "0000000000000",
    ] {
        assert!(Isbn::parse(text).is_ok(), "{text}");
    }
}

#[test]
fn errors_display() {
    assert!(!IsbnError::BadChecksum.to_string().is_empty());
    let e: Box<dyn std::error::Error> = Box::new(IsbnError::WrongLength { digits: 3 });
    assert!(e.to_string().contains('3'));
}
