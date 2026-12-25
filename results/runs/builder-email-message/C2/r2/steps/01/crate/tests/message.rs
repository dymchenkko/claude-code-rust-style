//! Tests for composing, validating, and rendering messages.

use mailcompose::{Message, MessageError};

#[test]
fn new_creates_minimal_message() -> Result<(), MessageError> {
    let msg = Message::new("alice@example.com", "bob@example.com")?;

    assert_eq!(msg.from(), "alice@example.com");
    assert_eq!(msg.to().collect::<Vec<_>>(), ["bob@example.com"]);
    assert_eq!(msg.cc().len(), 0);
    assert_eq!(msg.bcc().len(), 0);
    assert_eq!(msg.reply_to(), None);
    assert_eq!(msg.subject(), "");
    assert_eq!(msg.body(), "");
    assert_eq!(msg.headers().len(), 0);
    assert_eq!(
        msg.render(),
        "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n"
    );
    Ok(())
}

#[test]
fn compose_with_every_optional_part() -> Result<(), MessageError> {
    let msg = Message::builder("alice@example.com", "bob@example.com")
        .to("carol@example.com")
        .cc("dave@example.com")
        .cc("erin@example.com")
        .bcc("audit@example.com")
        .reply_to("support@example.com")
        .subject("Quarterly report")
        .header("X-Priority", "1")
        .header("X-Mailer", "mailcompose")
        .body("Hi all,\n\nNumbers attached.\n")
        .build()?;

    assert_eq!(
        msg.render(),
        "From: alice@example.com\n\
         To: bob@example.com, carol@example.com\n\
         Cc: dave@example.com, erin@example.com\n\
         Reply-To: support@example.com\n\
         Subject: Quarterly report\n\
         X-Priority: 1\n\
         X-Mailer: mailcompose\n\
         \n\
         Hi all,\n\nNumbers attached.\n"
    );
    Ok(())
}

#[test]
fn compose_with_some_optional_parts() -> Result<(), MessageError> {
    // Reply-To and a body, but no Cc and no subject.
    let msg = Message::builder("alice@example.com", "bob@example.com")
        .reply_to("noreply@example.com")
        .body("Automated notice.")
        .build()?;

    assert_eq!(
        msg.render(),
        "From: alice@example.com\n\
         To: bob@example.com\n\
         Reply-To: noreply@example.com\n\
         Subject: \n\
         \n\
         Automated notice."
    );
    Ok(())
}

#[test]
fn setters_can_be_called_in_any_order() -> Result<(), MessageError> {
    let a = Message::builder("a@x.org", "b@x.org")
        .header("X-A", "1")
        .subject("S")
        .cc("c@x.org")
        .build()?;
    let b = Message::builder("a@x.org", "b@x.org")
        .cc("c@x.org")
        .subject("S")
        .header("X-A", "1")
        .build()?;
    assert_eq!(a, b);
    assert_eq!(a.render(), b.render());
    Ok(())
}

#[test]
fn custom_headers_keep_insertion_order() -> Result<(), MessageError> {
    let msg = Message::builder("a@x.org", "b@x.org")
        .header("X-Zeta", "z")
        .header("X-Alpha", "a")
        .header("X-Zeta", "again")
        .build()?;

    assert_eq!(
        msg.headers().collect::<Vec<_>>(),
        [("X-Zeta", "z"), ("X-Alpha", "a"), ("X-Zeta", "again")]
    );
    assert!(
        msg.render()
            .ends_with("Subject: \nX-Zeta: z\nX-Alpha: a\nX-Zeta: again\n\n")
    );
    Ok(())
}

#[test]
fn bcc_is_kept_but_never_rendered() -> Result<(), MessageError> {
    let msg = Message::builder("a@x.org", "b@x.org")
        .bcc("secret1@x.org")
        .bcc("secret2@x.org")
        .build()?;

    assert_eq!(
        msg.bcc().collect::<Vec<_>>(),
        ["secret1@x.org", "secret2@x.org"]
    );
    let rendered = msg.render();
    assert!(!rendered.contains("secret"));
    assert!(!rendered.contains("Bcc"));
    Ok(())
}

#[test]
fn later_reply_to_subject_and_body_replace_earlier_ones() -> Result<(), MessageError> {
    let msg = Message::builder("a@x.org", "b@x.org")
        .reply_to("first@x.org")
        .reply_to("second@x.org")
        .subject("draft")
        .subject("final")
        .body("old")
        .body("new")
        .build()?;

    assert_eq!(msg.reply_to(), Some("second@x.org"));
    assert_eq!(msg.subject(), "final");
    assert_eq!(msg.body(), "new");
    Ok(())
}

#[test]
fn invalid_addresses_are_rejected() {
    for bad in [
        "",
        "plain",
        "@x.org",
        "a@",
        "a@@x.org",
        "a@b@x.org",
        "a@x.org\nBcc: z@x.org",
    ] {
        let err = Message::new("a@x.org", bad).unwrap_err();
        assert!(err.is_invalid_address(), "{bad:?} should be rejected");
        assert_eq!(err.field(), "To");
        assert_eq!(err.value(), bad);
    }
}

#[test]
fn invalid_address_in_any_field_is_rejected() {
    let base = || Message::builder("a@x.org", "b@x.org");
    let cases = [
        (Message::builder("bad", "b@x.org"), "From"),
        (base().to("bad"), "To"),
        (base().cc("bad"), "Cc"),
        (base().bcc("bad"), "Bcc"),
        (base().reply_to("bad"), "Reply-To"),
    ];
    for (builder, field) in cases {
        let err = builder.build().unwrap_err();
        assert!(err.is_invalid_address());
        assert_eq!(err.field(), field);
        assert!(err.to_string().contains(field));
    }
}

#[test]
fn line_breaks_in_subject_or_header_values_are_rejected() {
    let err = Message::builder("a@x.org", "b@x.org")
        .subject("hi\nBcc: z@x.org")
        .build()
        .unwrap_err();
    assert!(err.is_invalid_header_value());
    assert_eq!(err.field(), "Subject");

    let err = Message::builder("a@x.org", "b@x.org")
        .header("X-Note", "a\r\nb")
        .build()
        .unwrap_err();
    assert!(err.is_invalid_header_value());
    assert_eq!(err.field(), "X-Note");
}

#[test]
fn malformed_or_reserved_header_names_are_rejected() {
    for bad in [
        "",
        "X Note",
        "X:Note",
        "X-Ünicode",
        "Bcc",
        "subject",
        "REPLY-TO",
    ] {
        let err = Message::builder("a@x.org", "b@x.org")
            .header(bad, "v")
            .build()
            .unwrap_err();
        assert!(err.is_invalid_header_name(), "{bad:?} should be rejected");
    }
}

#[test]
fn body_may_contain_anything() -> Result<(), MessageError> {
    let msg = Message::builder("a@x.org", "b@x.org")
        .body("Line 1\r\nFrom: spoof@x.org\n")
        .build()?;
    assert!(msg.render().ends_with("\n\nLine 1\r\nFrom: spoof@x.org\n"));
    Ok(())
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Message>();
    assert_send_sync::<mailcompose::MessageBuilder>();
    assert_send_sync::<MessageError>();
}
