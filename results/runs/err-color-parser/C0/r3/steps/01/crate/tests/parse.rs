use colorparse::{ErrorKind, ParseError, Rgb, parse_color};

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

fn err(text: &str) -> (ErrorKind, usize) {
    let e = parse_color(text).expect_err(text);
    (e.kind(), e.offset())
}

#[test]
fn short_hex() {
    assert_eq!(parse_color("#f80"), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color("#000"), Ok(rgb(0, 0, 0)));
    assert_eq!(parse_color("#FfF"), Ok(rgb(255, 255, 255)));
}

#[test]
fn long_hex() {
    assert_eq!(parse_color("#ff8800"), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color("#FF8800"), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color("#0a1B2c"), Ok(rgb(10, 27, 44)));
}

#[test]
fn rgb_function() {
    assert_eq!(parse_color("rgb(255, 136, 0)"), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color("rgb(255,136,0)"), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color("rgb(  1 ,  2 ,  3  )"), Ok(rgb(1, 2, 3)));
    assert_eq!(parse_color("RGB(0, 0, 0)"), Ok(rgb(0, 0, 0)));
    assert_eq!(parse_color("rgb(007, 0, 255)"), Ok(rgb(7, 0, 255)));
}

#[test]
fn names() {
    assert_eq!(parse_color("black"), Ok(rgb(0, 0, 0)));
    assert_eq!(parse_color("white"), Ok(rgb(255, 255, 255)));
    assert_eq!(parse_color("red"), Ok(rgb(255, 0, 0)));
    assert_eq!(parse_color("green"), Ok(rgb(0, 128, 0)));
    assert_eq!(parse_color("blue"), Ok(rgb(0, 0, 255)));
    assert_eq!(parse_color("BLUE"), Ok(rgb(0, 0, 255)));
    assert_eq!(parse_color("GrEeN"), Ok(rgb(0, 128, 0)));
}

#[test]
fn surrounding_spaces_are_ignored() {
    assert_eq!(parse_color("  #f80  "), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color(" red"), Ok(rgb(255, 0, 0)));
    assert_eq!(parse_color("rgb(1, 2, 3)   "), Ok(rgb(1, 2, 3)));
}

#[test]
fn from_str_matches_parse_color() {
    assert_eq!("#f80".parse::<Rgb>(), Ok(rgb(255, 136, 0)));
    assert_eq!("nope".parse::<Rgb>(), parse_color("nope"));
}

#[test]
fn empty() {
    assert_eq!(err(""), (ErrorKind::Empty, 0));
    assert_eq!(err("   "), (ErrorKind::Empty, 3));
}

#[test]
fn unknown_format() {
    assert_eq!(err("purple"), (ErrorKind::UnknownFormat, 0));
    assert_eq!(err("  ff8800"), (ErrorKind::UnknownFormat, 2));
    assert_eq!(err("reds"), (ErrorKind::UnknownFormat, 0));
    assert_eq!(err("\tred"), (ErrorKind::UnknownFormat, 0));
}

#[test]
fn hex_errors() {
    assert_eq!(err("#"), (ErrorKind::InvalidHexLength, 1));
    assert_eq!(err("#ff"), (ErrorKind::InvalidHexLength, 1));
    assert_eq!(err("#ff88"), (ErrorKind::InvalidHexLength, 1));
    assert_eq!(err("  #ff88001"), (ErrorKind::InvalidHexLength, 3));
    assert_eq!(err("#ffg"), (ErrorKind::InvalidHexDigit, 3));
    assert_eq!(err("#ff 880"), (ErrorKind::InvalidHexDigit, 3));
    assert_eq!(err("#ff88é0"), (ErrorKind::InvalidHexDigit, 5));
    // A bad digit is reported even when the length is also wrong.
    assert_eq!(err("#fz"), (ErrorKind::InvalidHexDigit, 2));
}

#[test]
fn rgb_errors() {
    assert_eq!(err("rgb"), (ErrorKind::ExpectedOpenParen, 3));
    assert_eq!(err("rgb 1, 2, 3)"), (ErrorKind::ExpectedOpenParen, 3));
    assert_eq!(err("rgb1, 2, 3)"), (ErrorKind::ExpectedOpenParen, 3));
    assert_eq!(err("rgb(1, 2, 3"), (ErrorKind::ExpectedCloseParen, 11));
    assert_eq!(err("rgb(1, 2, 3  "), (ErrorKind::ExpectedCloseParen, 11));
    assert_eq!(err("rgb(1, 2, 3, 4)"), (ErrorKind::ExpectedCloseParen, 11));
    assert_eq!(err("rgb(1, 2)"), (ErrorKind::ExpectedComma, 8));
    assert_eq!(err("rgb(1 2 3)"), (ErrorKind::ExpectedComma, 6));
    assert_eq!(err("rgb(1, , 3)"), (ErrorKind::ExpectedNumber, 7));
    assert_eq!(err("rgb()"), (ErrorKind::ExpectedNumber, 4));
    assert_eq!(err("rgb(-1, 2, 3)"), (ErrorKind::ExpectedNumber, 4));
    assert_eq!(err("rgb(+1, 2, 3)"), (ErrorKind::ExpectedNumber, 4));
    assert_eq!(err("rgb(1.5, 2, 3)"), (ErrorKind::ExpectedComma, 5));
    assert_eq!(err("rgb(1, 2, 3)x"), (ErrorKind::TrailingCharacters, 12));
    assert_eq!(err("rgb(1, 2, 3) )"), (ErrorKind::TrailingCharacters, 12));
}

#[test]
fn out_of_range() {
    assert_eq!(err("rgb(256, 0, 0)"), (ErrorKind::ValueOutOfRange, 4));
    assert_eq!(err("rgb(255, 300, 0)"), (ErrorKind::ValueOutOfRange, 9));
    assert_eq!(
        err("rgb(0, 0, 99999999999999999999999)"),
        (ErrorKind::ValueOutOfRange, 10)
    );
}

#[test]
fn offsets_are_char_boundaries() {
    for text in ["é", "#é", "rgb(é)", "rgb(1,é", "redé", "  ü  "] {
        let e = parse_color(text).unwrap_err();
        assert!(e.offset() <= text.len());
        assert!(text.is_char_boundary(e.offset()), "{text:?}: {e}");
    }
}

#[test]
fn error_display_and_traits() {
    let e = parse_color("rgb(1, 2, 300)").unwrap_err();
    assert_eq!(e.to_string(), "color component is greater than 255 at byte 10");
    let _: &dyn std::error::Error = &e;
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<ParseError>();
}
