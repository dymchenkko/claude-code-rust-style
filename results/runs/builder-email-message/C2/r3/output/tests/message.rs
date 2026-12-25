//! Tests showing how users compose messages through the public API.

use mailcompose::{Message, MessageError};

#[test]
fn new_creates_minimal_message() -> Result<(), MessageError> {
    let message = Message::new("alice@example.com", "bob@example.com")?;

    assert_eq!(message.from(), "alice@example.com");
    assert_eq!(message.to().collect::<Vec<_>>(), ["bob@example.com"]);
    assert_eq!(message.cc().len(), 0);
    assert_eq!(message.bcc().len(), 0);
    assert_eq!(message.reply_to(), None);
    assert_eq!(message.subject(), "");
    assert_eq!(message.body(), "");
    assert_eq!(message.headers().len(), 0);
    assert_eq!(
        message.render(),
        "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n"
    );
    Ok(())
}

#[test]
fn builder_with_every_optional_part() -> Result<(), MessageError> {
    let message = Message::builder("alice@example.com", "bob@example.com")
        .to("carol@example.com")
        .cc("dave@example.com")
        .cc("erin@example.com")
        .bcc("audit@example.com")
        .reply_to("support@example.com")
        .subject("Quarterly report")
        .header("X-Priority", "1")
        .header("X-Mailer", "mailcompose")
        .body("Hi all,\n\nThe report is attached.\n")
        .build()?;

    assert_eq!(
        message.render(),
        "From: alice@example.com\n\
         To: bob@example.com, carol@example.com\n\
         Cc: dave@example.com, erin@example.com\n\
         Reply-To: support@example.com\n\
         Subject: Quarterly report\n\
         X-Priority: 1\n\
         X-Mailer: mailcompose\n\
         \n\
         Hi all,\n\nThe report is attached.\n"
    );
    assert_eq!(message.bcc().collect::<Vec<_>>(), ["audit@example.com"]);
    Ok(())
}

#[test]
fn builder_with_some_optional_parts() -> Result<(), MessageError> {
    // Order of builder calls does not affect header order in the output.
    let message = Message::builder("alice@example.com", "bob@example.com")
        .header("X-Tracking", "abc123")
        .body("See you there.")
        .reply_to("events@example.com")
        .build()?;

    assert_eq!(
        message.render(),
        "From: alice@example.com\n\
         To: bob@example.com\n\
         Reply-To: events@example.com\n\
         Subject: \n\
         X-Tracking: abc123\n\
         \n\
         See you there."
    );
    Ok(())
}

#[test]
fn bcc_is_never_rendered() -> Result<(), MessageError> {
    let message = Message::builder("alice@example.com", "bob@example.com")
        .bcc("secret@example.com")
        .build()?;

    assert!(!message.render().contains("secret@example.com"));
    assert!(!message.render().contains("Bcc"));
    Ok(())
}

#[test]
fn custom_headers_keep_insertion_order() -> Result<(), MessageError> {
    let message = Message::builder("alice@example.com", "bob@example.com")
        .header("X-B", "2")
        .header("X-A", "1")
        .header("X-B", "3")
        .build()?;

    assert_eq!(
        message.headers().collect::<Vec<_>>(),
        [("X-B", "2"), ("X-A", "1"), ("X-B", "3")]
    );
    assert!(message.render().contains("X-B: 2\nX-A: 1\nX-B: 3\n\n"));
    Ok(())
}

#[test]
fn display_matches_render() -> Result<(), MessageError> {
    let message = Message::builder("alice@example.com", "bob@example.com")
        .subject("Hi")
        .build()?;
    assert_eq!(message.to_string(), message.render());
    Ok(())
}

#[test]
fn invalid_addresses_are_rejected() {
    for bad in [
        "",
        "plain",
        "@example.com",
        "alice@",
        "a@b@c",
        "@",
        "a@b\nBcc: x@y",
    ] {
        let err = Message::new(bad, "bob@example.com").unwrap_err();
        assert!(err.is_invalid_address(), "from {bad:?}");
        let err = Message::new("alice@example.com", bad).unwrap_err();
        assert!(err.is_invalid_address(), "to {bad:?}");
    }
}

#[test]
fn invalid_optional_addresses_are_rejected() {
    let base = || Message::builder("alice@example.com", "bob@example.com");
    let cases = [
        base().to("nope"),
        base().cc("nope"),
        base().bcc("nope"),
        base().reply_to("nope"),
    ];
    for builder in cases {
        let err = builder.build().unwrap_err();
        assert!(err.is_invalid_address());
        assert!(!err.is_invalid_header());
        assert!(err.to_string().contains("\"nope\""), "{err}");
    }
}

#[test]
fn header_injection_is_rejected() {
    let base = || Message::builder("alice@example.com", "bob@example.com");
    let cases = [
        base().subject("Hi\nBcc: evil@example.com"),
        base().header("X-Ok", "a\r\nInjected: yes"),
        base().header("Bad Name", "v"),
        base().header("Bad:Name", "v"),
        base().header("", "v"),
    ];
    for builder in cases {
        let err = builder.build().unwrap_err();
        assert!(err.is_invalid_header(), "{err}");
    }
}

#[test]
fn reply_to_and_subject_are_replaced_when_set_twice() -> Result<(), MessageError> {
    let message = Message::builder("alice@example.com", "bob@example.com")
        .reply_to("first@example.com")
        .reply_to("second@example.com")
        .subject("Draft")
        .subject("Final")
        .build()?;
    assert_eq!(message.reply_to(), Some("second@example.com"));
    assert_eq!(message.subject(), "Final");
    Ok(())
}

#[test]
fn public_types_are_thread_safe() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Message>();
    assert_send_sync::<mailcompose::MessageBuilder>();
    assert_send_sync::<MessageError>();
}
