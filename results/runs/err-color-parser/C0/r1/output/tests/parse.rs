use colorparse::{ErrorKind, ParseColorError, Rgb, parse_color};

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

#[track_caller]
fn ok(text: &str, expected: Rgb) {
    assert_eq!(parse_color(text), Ok(expected), "input {text:?}");
}

#[track_caller]
fn err(text: &str, offset: usize, kind: ErrorKind) {
    let e = parse_color(text).expect_err(text);
    assert_eq!((e.offset(), e.kind()), (offset, kind), "input {text:?}");
    assert!(text.is_char_boundary(e.offset()));
}

#[test]
fn short_hex() {
    ok("#f80", rgb(255, 136, 0));
    ok("#000", rgb(0, 0, 0));
    ok("#FfF", rgb(255, 255, 255));
    ok("#1aB", rgb(0x11, 0xaa, 0xbb));
}

#[test]
fn long_hex() {
    ok("#ff8800", rgb(255, 136, 0));
    ok("#FF8800", rgb(255, 136, 0));
    ok("#0a0B0c", rgb(10, 11, 12));
    ok("#123456", rgb(0x12, 0x34, 0x56));
}

#[test]
fn functional() {
    ok("rgb(255, 136, 0)", rgb(255, 136, 0));
    ok("rgb(255,136,0)", rgb(255, 136, 0));
    ok("rgb(  1 ,2 ,  3  )", rgb(1, 2, 3));
    ok("rgb(0,0,0)", rgb(0, 0, 0));
    ok("rgb(007, 0255, 00)", rgb(7, 255, 0));
    ok("RGB(1,2,3)", rgb(1, 2, 3));
}

#[test]
fn names() {
    ok("black", rgb(0, 0, 0));
    ok("white", rgb(255, 255, 255));
    ok("red", rgb(255, 0, 0));
    ok("green", rgb(0, 128, 0));
    ok("blue", rgb(0, 0, 255));
    ok("BLUE", rgb(0, 0, 255));
    ok("GrEeN", rgb(0, 128, 0));
}

#[test]
fn surrounding_spaces_ignored() {
    ok("  #f80  ", rgb(255, 136, 0));
    ok(" red", rgb(255, 0, 0));
    ok("rgb(1,2,3)   ", rgb(1, 2, 3));
}

#[test]
fn from_str() {
    assert_eq!("#f80".parse::<Rgb>(), Ok(rgb(255, 136, 0)));
    assert!("nope".parse::<Rgb>().is_err());
}

#[test]
fn empty() {
    err("", 0, ErrorKind::Empty);
    err("   ", 3, ErrorKind::Empty);
}

#[test]
fn unexpected_start() {
    err("123", 0, ErrorKind::UnexpectedChar);
    err("  (1,2,3)", 2, ErrorKind::UnexpectedChar);
    err("é", 0, ErrorKind::UnexpectedChar);
    err("\tred", 0, ErrorKind::UnexpectedChar);
}

#[test]
fn hex_errors() {
    err("#", 1, ErrorKind::InvalidHexLength);
    err("#ff", 1, ErrorKind::InvalidHexLength);
    err("#ffff", 1, ErrorKind::InvalidHexLength);
    err("  #fffffff", 3, ErrorKind::InvalidHexLength);
    err("#ffg", 3, ErrorKind::InvalidHexDigit);
    err("#12345z", 6, ErrorKind::InvalidHexDigit);
    err("#ff 000", 3, ErrorKind::InvalidHexDigit);
    err("##fff", 1, ErrorKind::InvalidHexDigit);
    err("#ffé", 3, ErrorKind::InvalidHexDigit);
}

#[test]
fn name_errors() {
    err("purple", 0, ErrorKind::UnknownName);
    err("  rd", 2, ErrorKind::UnknownName);
    err("redd", 0, ErrorKind::UnknownName);
    err("red!", 3, ErrorKind::TrailingChars);
    err("red blue", 3, ErrorKind::TrailingChars);
    err("bluë", 0, ErrorKind::UnknownName);
}

#[test]
fn functional_errors() {
    err("rgb", 3, ErrorKind::ExpectedOpenParen);
    err("rgb (1,2,3)", 3, ErrorKind::ExpectedOpenParen);
    err("rgb1,2,3)", 3, ErrorKind::ExpectedOpenParen);
    err("rgb()", 4, ErrorKind::ExpectedNumber);
    err("rgb(1,,3)", 6, ErrorKind::ExpectedNumber);
    err("rgb(-1,2,3)", 4, ErrorKind::ExpectedNumber);
    err("rgb(+1,2,3)", 4, ErrorKind::ExpectedNumber);
    err("rgb(1.5,2,3)", 5, ErrorKind::ExpectedComma);
    err("rgb(1 2 3)", 6, ErrorKind::ExpectedComma);
    err("rgb(1,2)", 7, ErrorKind::ExpectedComma);
    err("rgb(1,2", 7, ErrorKind::ExpectedComma);
    err("rgb(1,2,3", 9, ErrorKind::ExpectedCloseParen);
    err("rgb(1,2,3   ", 9, ErrorKind::ExpectedCloseParen);
    err("rgb(1,2,3,4)", 9, ErrorKind::ExpectedCloseParen);
    err("rgb(1,2,3))", 10, ErrorKind::TrailingChars);
    err("rgb(1,2,3) red", 10, ErrorKind::TrailingChars);
}

#[test]
fn out_of_range() {
    err("rgb(256, 0, 0)", 4, ErrorKind::OutOfRange);
    err("rgb(255, 300, 0)", 9, ErrorKind::OutOfRange);
    err("rgb(0, 0,  1000)", 11, ErrorKind::OutOfRange);
    err("rgb(99999999999999999999999,0,0)", 4, ErrorKind::OutOfRange);
}

#[test]
fn error_is_std_error_with_message() {
    let e: ParseColorError = parse_color("#ffg").unwrap_err();
    assert_eq!(e.to_string(), "invalid hex digit at byte 3");
    let _: &dyn std::error::Error = &e;
    fn assert_traits<T: Send + Sync + Clone + 'static>() {}
    assert_traits::<ParseColorError>();
}
