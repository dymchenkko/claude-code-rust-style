//! Shows how a user composes messages through the public API.

use mailcompose::{Address, Message, MessageError};

#[test]
fn compose_with_every_optional_part() -> Result<(), MessageError> {
    let message = Message::builder("alice@example.com", "bob@example.com")
        .to("dave@example.com")
        .cc("carol@example.com")
        .cc("erin@example.com")
        .bcc("audit@example.com")
        .reply_to("team@example.com")
        .subject("Quarterly report")
        .header("X-Priority", "1")
        .header("X-Mailer", "mailcompose")
        .body("Hi all,\n\nThe report is ready.\n")
        .build()?;

    assert_eq!(
        message.render(),
        "From: alice@example.com\n\
         To: bob@example.com, dave@example.com\n\
         Cc: carol@example.com, erin@example.com\n\
         Reply-To: team@example.com\n\
         Subject: Quarterly report\n\
         X-Priority: 1\n\
         X-Mailer: mailcompose\n\
         \n\
         Hi all,\n\nThe report is ready.\n"
    );
    assert!(!message.render().contains("audit@example.com"));
    assert_eq!(message.bcc(), [Address::new("audit@example.com").unwrap()]);
    Ok(())
}

#[test]
fn compose_with_some_optional_parts() -> Result<(), MessageError> {
    // Only Bcc and a custom header: no Cc or Reply-To lines are rendered.
    let message = Message::builder("alice@example.com", "bob@example.com")
        .bcc("boss@example.com")
        .header("X-Tracking", "abc123")
        .build()?;

    assert_eq!(
        message.render(),
        "From: alice@example.com\n\
         To: bob@example.com\n\
         Subject: \n\
         X-Tracking: abc123\n\
         \n"
    );
    Ok(())
}

#[test]
fn custom_headers_keep_insertion_order() -> Result<(), MessageError> {
    let message = Message::builder("a@x", "b@y")
        .header("X-Z", "1")
        .header("X-A", "2")
        .header("X-Z", "3")
        .build()?;

    let headers: Vec<_> = message.headers().collect();
    assert_eq!(headers, [("X-Z", "1"), ("X-A", "2"), ("X-Z", "3")]);
    assert!(message.render().contains("X-Z: 1\nX-A: 2\nX-Z: 3\n\n"));
    Ok(())
}

#[test]
fn builder_can_be_filled_conditionally() -> Result<(), MessageError> {
    let cc_list = ["c1@example.com", "c2@example.com"];
    let mut builder = Message::builder("a@example.com", "b@example.com").subject("Hi");
    for cc in cc_list {
        builder = builder.cc(cc);
    }
    let message = builder.build()?;
    assert_eq!(message.cc().len(), 2);
    Ok(())
}

#[test]
fn invalid_address_is_rejected_at_creation() {
    let err = Message::builder("alice@example.com", "bob@example.com")
        .cc("not-an-address")
        .build()
        .unwrap_err();
    assert!(err.is_invalid_address());
    assert_eq!(err.to_string(), "invalid Cc address \"not-an-address\"");
}
