//! Integration tests for composing and rendering messages.

use mailcompose::{Address, Message};

fn addr(s: &str) -> Address {
    Address::new(s).unwrap()
}

#[test]
fn minimal_message_renders_required_headers_only() {
    let msg = Message::new(addr("alice@example.com"), addr("bob@example.com"));

    assert_eq!(
        msg.render(),
        "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n"
    );
    assert_eq!(msg.to().len(), 1);
    assert!(msg.cc().is_empty());
    assert!(msg.bcc().is_empty());
    assert!(msg.reply_to().is_none());
    assert_eq!(msg.headers().len(), 0);
}

#[test]
fn compose_message_with_all_optional_parts() {
    let msg = Message::builder(addr("alice@example.com"), addr("bob@example.com"))
        .to(addr("dave@example.com"))
        .cc(addr("carol@example.com"))
        .cc(addr("erin@example.com"))
        .bcc(addr("audit@example.com"))
        .reply_to(addr("team@example.com"))
        .subject("Quarterly report")
        .header("X-Priority", "1")
        .header("X-Mailer", "mailcompose")
        .body("Hi all,\nthe report is attached.\n")
        .build()
        .unwrap();

    assert_eq!(
        msg.render(),
        "From: alice@example.com\n\
         To: bob@example.com, dave@example.com\n\
         Cc: carol@example.com, erin@example.com\n\
         Reply-To: team@example.com\n\
         Subject: Quarterly report\n\
         X-Priority: 1\n\
         X-Mailer: mailcompose\n\
         \n\
         Hi all,\nthe report is attached.\n"
    );
}

#[test]
fn compose_message_with_some_optional_parts() {
    // Reply-To and custom header without Cc: the Cc line is omitted entirely.
    let msg = Message::builder(addr("alice@example.com"), addr("bob@example.com"))
        .reply_to(addr("noreply@example.com"))
        .header("X-Tag", "newsletter")
        .build()
        .unwrap();

    assert_eq!(
        msg.render(),
        "From: alice@example.com\n\
         To: bob@example.com\n\
         Reply-To: noreply@example.com\n\
         Subject: \n\
         X-Tag: newsletter\n\
         \n"
    );
}

#[test]
fn bcc_recipients_are_kept_but_never_rendered() {
    let msg = Message::builder(addr("alice@example.com"), addr("bob@example.com"))
        .bcc(addr("secret1@example.com"))
        .bcc(addr("secret2@example.com"))
        .build()
        .unwrap();

    let text = msg.render();
    assert!(!text.contains("secret"));
    assert!(!text.contains("Bcc"));
    assert_eq!(
        msg.bcc(),
        [addr("secret1@example.com"), addr("secret2@example.com")]
    );
}

#[test]
fn custom_headers_keep_insertion_order_and_duplicates() {
    let msg = Message::builder(addr("a@x"), addr("b@x"))
        .header("X-B", "2")
        .header("X-A", "1")
        .header("X-B", "3")
        .build()
        .unwrap();

    let headers: Vec<_> = msg.headers().collect();
    assert_eq!(headers, [("X-B", "2"), ("X-A", "1"), ("X-B", "3")]);
    assert!(msg.render().contains("X-B: 2\nX-A: 1\nX-B: 3\n\n"));
}

#[test]
fn later_subject_and_reply_to_replace_earlier_ones() {
    let msg = Message::builder(addr("a@x"), addr("b@x"))
        .subject("draft")
        .subject("final")
        .reply_to(addr("old@x"))
        .reply_to(addr("new@x"))
        .build()
        .unwrap();

    assert_eq!(msg.subject(), "final");
    assert_eq!(msg.reply_to(), Some(&addr("new@x")));
}

#[test]
fn invalid_addresses_are_rejected() {
    for bad in [
        "",
        "@",
        "alice",
        "@example.com",
        "alice@",
        "a@b@c",
        "alice @example.com",
        "alice@example.com\nBcc: x@y",
    ] {
        let err = Address::new(bad).unwrap_err();
        assert_eq!(err.input(), bad);
    }
}

#[test]
fn address_parses_via_from_str_and_try_from() {
    let parsed: Address = "alice@example.com".parse().unwrap();
    let converted = Address::try_from(String::from("alice@example.com")).unwrap();
    assert_eq!(parsed, converted);
    assert_eq!(parsed.to_string(), "alice@example.com");
    assert!("nope".parse::<Address>().is_err());
}

#[test]
fn subject_with_line_break_is_rejected() {
    let err = Message::builder(addr("a@x"), addr("b@x"))
        .subject("hi\nBcc: evil@x")
        .build()
        .unwrap_err();

    assert!(err.is_line_break());
    assert_eq!(err.name(), "Subject");
}

#[test]
fn header_value_with_line_break_is_rejected() {
    let err = Message::builder(addr("a@x"), addr("b@x"))
        .header("X-Note", "one\r\ntwo")
        .build()
        .unwrap_err();

    assert!(err.is_line_break());
    assert_eq!(err.name(), "X-Note");
}

#[test]
fn malformed_header_names_are_rejected() {
    for bad in ["", "X Note", "X:Note", "X-Nöte"] {
        let err = Message::builder(addr("a@x"), addr("b@x"))
            .header(bad, "v")
            .build()
            .unwrap_err();
        assert!(err.is_invalid_name(), "{bad:?}");
    }
}

#[test]
fn reserved_header_names_are_rejected_case_insensitively() {
    for name in ["From", "to", "CC", "bcc", "reply-to", "Subject"] {
        let err = Message::builder(addr("a@x"), addr("b@x"))
            .header(name, "v")
            .build()
            .unwrap_err();
        assert!(err.is_reserved(), "{name:?}");
    }
}

#[test]
fn body_may_contain_arbitrary_lines() {
    let body = "line one\n\nFrom: not a header\n";
    let msg = Message::builder(addr("a@x"), addr("b@x"))
        .body(body)
        .build()
        .unwrap();

    assert!(msg.render().ends_with(&format!("\n\n{body}")));
}
