//! Integration tests for `parse_color`.

use colorparse::{ParseError, Rgb, parse_color};

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

fn ok(input: &str) -> Rgb {
    parse_color(input).unwrap_or_else(|e| panic!("{input:?} should parse: {e}"))
}

fn err(input: &str) -> ParseError {
    match parse_color(input) {
        Ok(c) => panic!("{input:?} should fail, got {c:?}"),
        Err(e) => e,
    }
}

/// Asserts the error kind (via predicate) and offset, and that exactly one kind matches.
fn assert_err(input: &str, kind: fn(&ParseError) -> bool, offset: usize) {
    let e = err(input);
    assert!(kind(&e), "{input:?}: wrong kind: {e}");
    assert_eq!(e.offset(), offset, "{input:?}: wrong offset: {e}");
    let kinds = [
        e.is_empty(),
        e.is_unknown_name(),
        e.is_invalid_hex_digit(),
        e.is_hex_length(),
        e.is_out_of_range(),
        e.is_missing_paren(),
        e.is_unexpected(),
    ];
    assert_eq!(
        kinds.iter().filter(|&&k| k).count(),
        1,
        "{input:?}: {kinds:?}"
    );
}

#[test]
fn short_hex_doubles_digits() {
    assert_eq!(ok("#f80"), rgb(255, 136, 0));
    assert_eq!(ok("#000"), rgb(0, 0, 0));
    assert_eq!(ok("#9aF"), rgb(0x99, 0xaa, 0xff));
}

#[test]
fn long_hex() {
    assert_eq!(ok("#ff8800"), rgb(255, 136, 0));
    assert_eq!(ok("#FF8800"), rgb(255, 136, 0));
    assert_eq!(ok("#123456"), rgb(0x12, 0x34, 0x56));
    assert_eq!(ok("#aBcDeF"), rgb(0xab, 0xcd, 0xef));
}

#[test]
fn short_and_long_hex_agree() {
    for (short, long) in [
        ("#f80", "#ff8800"),
        ("#abc", "#aabbcc"),
        ("#FFF", "#ffffff"),
    ] {
        assert_eq!(ok(short), ok(long));
    }
}

#[test]
fn rgb_function() {
    assert_eq!(ok("rgb(255, 136, 0)"), rgb(255, 136, 0));
    assert_eq!(ok("rgb(255,136,0)"), rgb(255, 136, 0));
    assert_eq!(ok("rgb(  255 ,136 ,  0  )"), rgb(255, 136, 0));
    assert_eq!(ok("RGB(1, 2, 3)"), rgb(1, 2, 3));
    assert_eq!(ok("rgb(0, 0, 0)"), rgb(0, 0, 0));
    assert_eq!(ok("rgb(007, 0255, 10)"), rgb(7, 255, 10));
}

#[test]
fn names() {
    assert_eq!(ok("black"), rgb(0, 0, 0));
    assert_eq!(ok("white"), rgb(255, 255, 255));
    assert_eq!(ok("red"), rgb(255, 0, 0));
    assert_eq!(ok("green"), rgb(0, 128, 0));
    assert_eq!(ok("blue"), rgb(0, 0, 255));
    assert_eq!(ok("BLUE"), rgb(0, 0, 255));
    assert_eq!(ok("GrEeN"), rgb(0, 128, 0));
}

#[test]
fn surrounding_whitespace_is_ignored() {
    assert_eq!(ok("  #f80  "), rgb(255, 136, 0));
    assert_eq!(ok("\t red\n"), rgb(255, 0, 0));
    assert_eq!(ok(" rgb(1,2,3) "), rgb(1, 2, 3));
}

#[test]
fn from_str_matches_parse_color() {
    assert_eq!("#f80".parse::<Rgb>().ok(), Some(rgb(255, 136, 0)));
    assert!("nope".parse::<Rgb>().unwrap_err().is_unknown_name());
}

#[test]
fn accepts_owned_strings() {
    assert_eq!(parse_color(String::from("red")).ok(), Some(rgb(255, 0, 0)));
}

#[test]
fn empty_input() {
    assert_err("", ParseError::is_empty, 0);
    assert_err("   ", ParseError::is_empty, 0);
}

#[test]
fn unknown_name() {
    assert_err("purple", ParseError::is_unknown_name, 0);
    assert_err("  reddish", ParseError::is_unknown_name, 2);
    assert_err("rgba(1,2,3)", ParseError::is_unknown_name, 0);
}

#[test]
fn invalid_hex_digit() {
    assert_err("#ff88zz", ParseError::is_invalid_hex_digit, 5);
    assert_err("#g00", ParseError::is_invalid_hex_digit, 1);
    assert_err(" #f8 0", ParseError::is_invalid_hex_digit, 4);
    // Offsets stay on char boundaries for non-ASCII input.
    let input = "#fé0";
    let e = err(input);
    assert!(e.is_invalid_hex_digit());
    assert_eq!(&input[e.offset()..], "é0");
}

#[test]
fn wrong_hex_length() {
    for input in ["#", "#f", "#ff", "#ff88", "#ff880", "#ff88001", "#ff880011"] {
        assert_err(input, ParseError::is_hex_length, 0);
    }
    assert_err("  #ff88", ParseError::is_hex_length, 2);
}

#[test]
fn out_of_range() {
    assert_err("rgb(256, 0, 0)", ParseError::is_out_of_range, 4);
    assert_err("rgb(0, 0, 1000)", ParseError::is_out_of_range, 10);
    assert_err(
        "rgb(0, 99999999999999999999, 0)",
        ParseError::is_out_of_range,
        7,
    );
}

#[test]
fn missing_paren() {
    assert_err("rgb(1, 2, 3", ParseError::is_missing_paren, 11);
    assert_err("rgb(1, 2, 3  ", ParseError::is_missing_paren, 11);
    assert_err("rgb 1, 2, 3)", ParseError::is_missing_paren, 3);
    assert_err("rgb", ParseError::is_missing_paren, 3);
    assert_err("rgb (1, 2, 3)", ParseError::is_missing_paren, 3);
    assert_err("rgb(1, 2, 3, 4)", ParseError::is_missing_paren, 11);
}

#[test]
fn unexpected_syntax() {
    assert_err("rgb(1, 2)", ParseError::is_unexpected, 8);
    assert_err("rgb(1 2 3)", ParseError::is_unexpected, 6);
    assert_err("rgb(, 2, 3)", ParseError::is_unexpected, 4);
    assert_err("rgb(-1, 2, 3)", ParseError::is_unexpected, 4);
    assert_err("rgb(1.5, 2, 3)", ParseError::is_unexpected, 5);
    assert_err("rgb(1, 2, 3)x", ParseError::is_unexpected, 12);
    assert_err("red!", ParseError::is_unexpected, 3);
    assert_err("red blue", ParseError::is_unexpected, 3);
    assert_err("123", ParseError::is_unexpected, 0);
}

#[test]
fn display_mentions_problem_and_offset() {
    let msg = err("rgb(1, 300, 0)").to_string();
    assert!(msg.contains("255"), "{msg}");
    assert!(msg.contains("byte 7"), "{msg}");
}

#[test]
fn error_is_std_error_send_sync() {
    fn check<T: std::error::Error + Send + Sync + 'static>() {}
    check::<ParseError>();
}
