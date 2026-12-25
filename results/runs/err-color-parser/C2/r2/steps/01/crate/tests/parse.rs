//! Integration tests for `parse_color`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "panicking is how tests fail"
)]

use colorparse::{ParseColorError, Rgb, parse_color};

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

fn err(text: &str) -> ParseColorError {
    match parse_color(text) {
        Ok(color) => panic!("expected {text:?} to fail, got {color:?}"),
        Err(e) => e,
    }
}

#[test]
fn short_hex() {
    assert_eq!(parse_color("#f80").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color("#000").unwrap(), rgb(0, 0, 0));
    assert_eq!(parse_color("#FfF").unwrap(), rgb(255, 255, 255));
}

#[test]
fn long_hex() {
    assert_eq!(parse_color("#ff8800").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color("#FF8800").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color("#0a1B2c").unwrap(), rgb(10, 27, 44));
}

#[test]
fn rgb_function() {
    assert_eq!(parse_color("rgb(255, 136, 0)").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color("rgb(255,136,0)").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color("rgb(  1 ,2  ,  3  )").unwrap(), rgb(1, 2, 3));
    assert_eq!(parse_color("rgb(0,0,0)").unwrap(), rgb(0, 0, 0));
    assert_eq!(parse_color("rgb(007, 0255, 10)").unwrap(), rgb(7, 255, 10));
}

#[test]
fn names() {
    assert_eq!(parse_color("black").unwrap(), rgb(0, 0, 0));
    assert_eq!(parse_color("white").unwrap(), rgb(255, 255, 255));
    assert_eq!(parse_color("red").unwrap(), rgb(255, 0, 0));
    assert_eq!(parse_color("green").unwrap(), rgb(0, 128, 0));
    assert_eq!(parse_color("blue").unwrap(), rgb(0, 0, 255));
    assert_eq!(parse_color("BLUE").unwrap(), rgb(0, 0, 255));
    assert_eq!(parse_color("GrEeN").unwrap(), rgb(0, 128, 0));
}

#[test]
fn surrounding_spaces_are_ignored() {
    assert_eq!(parse_color("  #f80  ").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color(" red").unwrap(), rgb(255, 0, 0));
    assert_eq!(parse_color("rgb(1,2,3)   ").unwrap(), rgb(1, 2, 3));
}

#[test]
fn from_str() {
    assert_eq!("#f80".parse::<Rgb>().unwrap(), rgb(255, 136, 0));
    assert!("nope".parse::<Rgb>().unwrap_err().is_unknown_format());
}

#[test]
fn empty() {
    for text in ["", "   "] {
        let e = err(text);
        assert!(e.is_empty(), "{text:?}: {e:?}");
        assert_eq!(e.offset(), text.len());
    }
}

#[test]
fn unknown_format() {
    for (text, offset) in [
        ("purple", 0),
        ("  purple", 2),
        ("redd", 0),
        ("red blue", 0),
        ("ff8800", 0),
        ("RGB(1,2,3)", 0),
        ("é", 0),
    ] {
        let e = err(text);
        assert!(e.is_unknown_format(), "{text:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{text:?}");
    }
}

#[test]
fn invalid_hex_digit() {
    for (text, offset) in [
        ("#ggg", 1),
        ("#12g456", 3),
        (" #ff880z", 7),
        ("#ff 880", 3),
        ("#fé0", 2),
    ] {
        let e = err(text);
        assert!(e.is_invalid_hex_digit(), "{text:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{text:?}");
    }
}

#[test]
fn invalid_hex_length() {
    for (text, offset) in [
        ("#", 0),
        ("#f", 0),
        ("#ff", 0),
        ("#ff88", 0),
        ("#ff880", 0),
        ("  #ff88000", 2),
        ("#ff8800ff", 0),
    ] {
        let e = err(text);
        assert!(e.is_invalid_hex_length(), "{text:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{text:?}");
    }
}

#[test]
fn out_of_range() {
    for (text, offset) in [
        ("rgb(256, 0, 0)", 4),
        ("rgb(0, 300, 0)", 7),
        ("rgb(0, 0,  1000)", 11),
        ("rgb(0, 0, 99999999999999999999999)", 10),
    ] {
        let e = err(text);
        assert!(e.is_out_of_range(), "{text:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{text:?}");
    }
}

#[test]
fn expected_number() {
    for (text, offset) in [
        ("rgb()", 4),
        ("rgb(, 1, 2)", 4),
        ("rgb(1, , 2)", 7),
        ("rgb(1, 2, )", 10),
        ("rgb(-1, 2, 3)", 4),
        ("rgb(+1, 2, 3)", 4),
        ("rgb(1.5, 2, 3)", 5),
        ("rgb(a, 2, 3)", 4),
        ("rgb(1, 2,", 9),
    ] {
        let e = err(text);
        assert!(
            e.is_expected_number() || e.is_expected_comma(),
            "{text:?}: {e:?}"
        );
        assert_eq!(e.offset(), offset, "{text:?}");
    }
    // A decimal point is not a comma.
    assert!(err("rgb(1.5, 2, 3)").is_expected_comma());
    assert!(err("rgb(a, 2, 3)").is_expected_number());
}

#[test]
fn expected_comma() {
    for (text, offset) in [
        ("rgb(1 2 3)", 6),
        ("rgb(1, 2)", 8),
        ("rgb(1)", 5),
        ("rgb(1; 2; 3)", 5),
    ] {
        let e = err(text);
        assert!(e.is_expected_comma(), "{text:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{text:?}");
    }
}

#[test]
fn missing_parenthesis() {
    for (text, offset) in [
        ("rgb", 3),
        ("rgb 1, 2, 3)", 3),
        ("rgb1, 2, 3)", 3),
        ("rgb(1, 2, 3", 11),
        ("rgb(1, 2, 3   ", 11),
        ("rgb(1, 2, 3, 4)", 11),
        ("rgb(1, 2, 3]", 11),
    ] {
        let e = err(text);
        assert!(e.is_missing_parenthesis(), "{text:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{text:?}");
    }
}

#[test]
fn trailing_characters() {
    for (text, offset) in [("rgb(1, 2, 3))", 12), ("rgb(1, 2, 3) x", 13)] {
        let e = err(text);
        assert!(e.is_trailing_characters(), "{text:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{text:?}");
    }
}

#[test]
fn exactly_one_kind_is_reported() {
    let e = err("rgb(256, 0, 0)");
    let kinds = [
        e.is_empty(),
        e.is_unknown_format(),
        e.is_invalid_hex_digit(),
        e.is_invalid_hex_length(),
        e.is_expected_number(),
        e.is_out_of_range(),
        e.is_expected_comma(),
        e.is_missing_parenthesis(),
        e.is_trailing_characters(),
    ];
    assert_eq!(kinds.iter().filter(|&&k| k).count(), 1);
}

#[test]
fn error_display_and_debug() {
    let e = err("rgb(256, 0, 0)");
    assert_eq!(
        e.to_string(),
        "color component is greater than 255 at byte offset 4"
    );
    let debug = format!("{e:?}");
    assert!(
        debug.contains("OutOfRange") && debug.contains("offset: 4"),
        "{debug}"
    );
}

#[test]
fn error_is_std_error_send_sync() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<ParseColorError>();
}

#[test]
fn offset_is_char_boundary_and_in_bounds() {
    for text in ["é", "#fé0", "rgb(é)", "rgb(1, 2, 3)é", "  ", "rgb(1,2,3"] {
        let e = err(text);
        assert!(e.offset() <= text.len(), "{text:?}");
        assert!(text.is_char_boundary(e.offset()), "{text:?}");
    }
}
