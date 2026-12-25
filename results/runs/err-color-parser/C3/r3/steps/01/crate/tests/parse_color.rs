//! Integration tests for `parse_color`.

use colorparse::{ParseError, Rgb, parse_color};

const ORANGE: Rgb = Rgb {
    r: 255,
    g: 136,
    b: 0,
};

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

fn err(input: &str) -> ParseError {
    match parse_color(input) {
        Ok(color) => panic!("{input:?} unexpectedly parsed as {color:?}"),
        Err(e) => e,
    }
}

#[test]
fn short_hex_doubles_each_digit() {
    assert_eq!(parse_color("#f80").unwrap(), ORANGE);
    assert_eq!(parse_color("#000").unwrap(), rgb(0, 0, 0));
    assert_eq!(parse_color("#fff").unwrap(), rgb(255, 255, 255));
    assert_eq!(parse_color("#123").unwrap(), rgb(0x11, 0x22, 0x33));
}

#[test]
fn short_and_long_hex_agree() {
    assert_eq!(
        parse_color("#f80").unwrap(),
        parse_color("#ff8800").unwrap()
    );
}

#[test]
fn long_hex() {
    assert_eq!(parse_color("#ff8800").unwrap(), ORANGE);
    assert_eq!(parse_color("#0a1B2c").unwrap(), rgb(0x0a, 0x1b, 0x2c));
}

#[test]
fn hex_is_case_insensitive() {
    assert_eq!(parse_color("#FF8800").unwrap(), ORANGE);
    assert_eq!(parse_color("#F80").unwrap(), ORANGE);
}

#[test]
fn rgb_function() {
    assert_eq!(parse_color("rgb(255,136,0)").unwrap(), ORANGE);
    assert_eq!(parse_color("rgb(255, 136, 0)").unwrap(), ORANGE);
    assert_eq!(parse_color("rgb(  255 ,  136 ,0  )").unwrap(), ORANGE);
    assert_eq!(parse_color("RGB(0, 0, 0)").unwrap(), rgb(0, 0, 0));
    assert_eq!(parse_color("rgb(007, 0, 0)").unwrap(), rgb(7, 0, 0));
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
    assert_eq!(parse_color("  #f80  ").unwrap(), ORANGE);
    assert_eq!(parse_color(" rgb(255, 136, 0) ").unwrap(), ORANGE);
    assert_eq!(parse_color("   red").unwrap(), rgb(255, 0, 0));
}

#[test]
fn accepts_owned_strings_and_from_str() {
    assert_eq!(parse_color(String::from("#f80")).unwrap(), ORANGE);
    assert_eq!("#f80".parse::<Rgb>().unwrap(), ORANGE);
    assert!("nope".parse::<Rgb>().unwrap_err().is_unknown_format());
}

#[test]
fn empty_input() {
    let e = err("");
    assert!(e.is_empty());
    assert_eq!(e.offset(), 0);

    let e = err("   ");
    assert!(e.is_empty());
    assert_eq!(e.offset(), 3);
}

#[test]
fn unknown_name_points_at_start_of_text() {
    let e = err("  purple");
    assert!(e.is_unknown_format());
    assert_eq!(e.offset(), 2);

    assert!(err("rgb 1, 2, 3").is_unknown_format());
    assert!(err("rgb (1, 2, 3)").is_unknown_format());
    assert!(err("red blue").is_unknown_format());
}

#[test]
fn other_whitespace_is_not_trimmed() {
    assert!(err("\tred").is_unknown_format());
    assert!(err("#f80\n").is_invalid_hex_digit());
}

#[test]
fn wrong_hex_length_points_at_hash() {
    for input in ["#", "#f", "#ff", "#ff88", "#ff880", "#ff88000", "#ff8800ff"] {
        let e = err(input);
        assert!(e.is_hex_length(), "{input}: {e}");
        assert_eq!(e.offset(), 0, "{input}");
    }
    let e = err("  #ff88");
    assert_eq!(e.offset(), 2);
}

#[test]
fn invalid_hex_digit_points_at_digit() {
    let e = err("#ff88zz");
    assert!(e.is_invalid_hex_digit());
    assert_eq!(e.offset(), 5);

    // Bad digit is reported even when the length is also wrong.
    let e = err("  #g");
    assert!(e.is_invalid_hex_digit());
    assert_eq!(e.offset(), 3);

    // Inner spaces are not allowed.
    let e = err("#ff 880");
    assert!(e.is_invalid_hex_digit());
    assert_eq!(e.offset(), 3);
}

#[test]
fn non_ascii_offsets_are_char_boundaries() {
    let input = "#ffé800";
    let e = err(input);
    assert!(e.is_invalid_hex_digit());
    assert_eq!(&input[e.offset()..], "é800");
}

#[test]
fn value_above_255_points_at_number() {
    let input = "rgb(10, 256, 0)";
    let e = err(input);
    assert!(e.is_out_of_range());
    assert_eq!(&input[e.offset()..], "256, 0)");

    let e = err("rgb(0, 0, 99999999999999999999999)");
    assert!(e.is_out_of_range());
    assert_eq!(e.offset(), 10);

    assert_eq!(
        parse_color("rgb(255, 255, 255)").unwrap(),
        rgb(255, 255, 255)
    );
}

#[test]
fn non_numeric_components() {
    for (input, offset) in [
        ("rgb(-1, 0, 0)", 4),
        ("rgb(+1, 0, 0)", 4),
        ("rgb(1.5, 0, 0)", 5),
        ("rgb(, 0, 0)", 4),
        ("rgb(1, , 0)", 7),
        ("rgb(1, x, 0)", 7),
        ("rgb()", 4),
        ("rgb(", 4),
    ] {
        let e = err(input);
        assert_eq!(e.offset(), offset, "{input}: {e}");
        if input == "rgb(1.5, 0, 0)" {
            assert!(e.is_expected_comma(), "{input}: {e}");
        } else {
            assert!(e.is_expected_number(), "{input}: {e}");
        }
    }
}

#[test]
fn too_few_components() {
    let e = err("rgb(1, 2)");
    assert!(e.is_expected_comma());
    assert_eq!(e.offset(), 8);

    let e = err("rgb(1 2 3)");
    assert!(e.is_expected_comma());
    assert_eq!(e.offset(), 6);
}

#[test]
fn missing_paren() {
    let input = "rgb(1, 2, 3";
    let e = err(input);
    assert!(e.is_missing_paren());
    assert_eq!(e.offset(), input.len());

    // Trailing spaces are trimmed first, so the offset is the end of content.
    let e = err("rgb(1, 2, 3   ");
    assert!(e.is_missing_paren());
    assert_eq!(e.offset(), 11);

    let e = err("rgb(1, 2, 3, 4)");
    assert!(e.is_missing_paren());
    assert_eq!(e.offset(), 11);
}

#[test]
fn trailing_input_after_rgb() {
    let e = err("rgb(1, 2, 3) x");
    assert!(e.is_trailing_input());
    assert_eq!(e.offset(), 13);

    assert!(err("rgb(1, 2, 3))").is_trailing_input());
}

#[test]
fn exactly_one_kind_reported() {
    let e = err("rgb(1, 2, 300)");
    let kinds = [
        e.is_empty(),
        e.is_unknown_format(),
        e.is_invalid_hex_digit(),
        e.is_hex_length(),
        e.is_expected_number(),
        e.is_out_of_range(),
        e.is_expected_comma(),
        e.is_missing_paren(),
        e.is_trailing_input(),
    ];
    assert_eq!(kinds.iter().filter(|&&k| k).count(), 1);
}

#[test]
fn display_mentions_offset() {
    let msg = err("#ff88zz").to_string();
    assert!(msg.starts_with("invalid color at byte 5:"), "{msg}");
}

#[test]
fn error_is_thread_safe_std_error() {
    fn check<T: std::error::Error + Send + Sync + 'static>() {}
    check::<ParseError>();
}
