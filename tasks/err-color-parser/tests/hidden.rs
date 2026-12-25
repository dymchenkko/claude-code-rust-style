#[macro_use]
mod support;

use colorparse::{parse_color, Rgb};

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

#[test]
fn hex_forms() {
    assert_eq!(v!(parse_color("#ff8800")), rgb(255, 136, 0));
    assert_eq!(v!(parse_color("#F80")), rgb(255, 136, 0));
    assert_eq!(v!(parse_color("  #000000 ")), rgb(0, 0, 0));
}

#[test]
fn functional_form() {
    assert_eq!(v!(parse_color("rgb(255, 136, 0)")), rgb(255, 136, 0));
    assert_eq!(v!(parse_color("rgb(1,2,3)")), rgb(1, 2, 3));
    assert_eq!(v!(parse_color("rgb( 0 , 0 , 255 )")), rgb(0, 0, 255));
}

#[test]
fn names() {
    assert_eq!(v!(parse_color("green")), rgb(0, 128, 0));
    assert_eq!(v!(parse_color("WHITE")), rgb(255, 255, 255));
    let owned = String::from("blue");
    assert_eq!(v!(parse_color(&owned)), rgb(0, 0, 255));
}

#[test]
fn rejects_invalid_text() {
    for bad in ["", "#", "#ff88", "#gg0000", "#ff88000", "rgb(256, 0, 0)", "rgb(1, 2)", "rgb(1, 2, 3", "rgb(1, 2, 3, 4)", "purple", "rgb(-1, 0, 0)"] {
        assert!(failed!(parse_color(bad)), "expected failure for {bad:?}");
    }
}
