//! Address validation.

use mailcompose::Address;

#[test]
fn accepts_one_at_with_text_on_both_sides() {
    for input in ["a@b", "alice@example.com", "first.last+tag@sub.example.org"] {
        let address = Address::parse(input).unwrap();
        assert_eq!(address.as_str(), input);
        assert_eq!(address.to_string(), input);
    }
}

#[test]
fn rejects_wrong_number_of_ats() {
    for input in ["", "alice", "example.com", "a@b@c", "@@", "a@@b"] {
        assert!(
            Address::parse(input).is_err(),
            "{input:?} should be rejected"
        );
    }
}

#[test]
fn rejects_empty_side() {
    for input in ["@", "@example.com", "alice@"] {
        assert!(
            Address::parse(input).is_err(),
            "{input:?} should be rejected"
        );
    }
}

#[test]
fn rejects_characters_that_would_break_headers() {
    for input in [
        "alice@example.com\nBcc: x@y",
        "al ice@example.com",
        "alice@exa\tmple.com",
        "\r@x",
    ] {
        assert!(
            Address::parse(input).is_err(),
            "{input:?} should be rejected"
        );
    }
}

#[test]
fn all_conversions_agree() {
    let input = "alice@example.com";
    let parsed: Address = input.parse().unwrap();
    assert_eq!(Address::try_from(input).unwrap(), parsed);
    assert_eq!(Address::try_from(input.to_owned()).unwrap(), parsed);
    Address::try_from(String::from("nope")).unwrap_err();
    assert_eq!(String::from(parsed), input);
}

#[test]
fn error_exposes_input_but_display_does_not() {
    let err = Address::parse("secret-user").unwrap_err();
    assert_eq!(err.input(), "secret-user");
    let shown = err.to_string();
    assert!(shown.contains("invalid email address"));
    assert!(!shown.contains("secret-user"));
}
