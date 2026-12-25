use mailcompose::{AddressError, AddressField, Message};

#[test]
fn new_creates_minimal_message() -> Result<(), AddressError> {
    let msg = Message::new("alice@example.com", "bob@example.com")?;

    assert_eq!(msg.from(), "alice@example.com");
    assert_eq!(msg.to(), ["bob@example.com"]);
    assert!(msg.cc().is_empty());
    assert!(msg.bcc().is_empty());
    assert_eq!(msg.reply_to(), None);
    assert_eq!(msg.subject(), "");
    assert_eq!(msg.body(), "");
    assert!(msg.headers().is_empty());
    assert_eq!(
        msg.render(),
        "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n"
    );
    Ok(())
}

#[test]
fn compose_with_every_optional_part() -> Result<(), AddressError> {
    let msg = Message::builder("alice@example.com", "bob@example.com")
        .to("dave@example.com")
        .cc("carol@example.com")
        .cc("erin@example.com")
        .bcc("secret@example.com")
        .reply_to("replies@example.com")
        .subject("Quarterly report")
        .header("X-Priority", "1")
        .header("X-Mailer", "mailcompose")
        .body("Hi all,\n\nThe report is attached.\n")
        .build()?;

    assert_eq!(msg.bcc(), ["secret@example.com"]);
    assert_eq!(
        msg.render(),
        "From: alice@example.com\n\
         To: bob@example.com, dave@example.com\n\
         Cc: carol@example.com, erin@example.com\n\
         Reply-To: replies@example.com\n\
         Subject: Quarterly report\n\
         X-Priority: 1\n\
         X-Mailer: mailcompose\n\
         \n\
         Hi all,\n\nThe report is attached.\n"
    );
    Ok(())
}

#[test]
fn compose_with_some_optional_parts() -> Result<(), AddressError> {
    // Reply-To and a body, but no Cc, Bcc, subject or custom headers.
    let msg = Message::builder("noreply@example.com", "user@example.com")
        .reply_to("support@example.com")
        .body("Your order has shipped.")
        .build()?;

    assert_eq!(
        msg.render(),
        "From: noreply@example.com\n\
         To: user@example.com\n\
         Reply-To: support@example.com\n\
         Subject: \n\
         \n\
         Your order has shipped."
    );
    Ok(())
}

#[test]
fn bcc_never_rendered() -> Result<(), AddressError> {
    let msg = Message::builder("a@example.com", "b@example.com")
        .bcc("hidden1@example.com")
        .bcc("hidden2@example.com")
        .build()?;

    assert!(!msg.render().contains("hidden"));
    assert!(!msg.render().contains("Bcc"));
    assert_eq!(msg.bcc(), ["hidden1@example.com", "hidden2@example.com"]);
    Ok(())
}

#[test]
fn custom_headers_keep_insertion_order() -> Result<(), AddressError> {
    let msg = Message::builder("a@example.com", "b@example.com")
        .header("X-B", "2")
        .header("X-A", "1")
        .header("X-B", "3")
        .build()?;

    assert_eq!(
        msg.headers(),
        [
            ("X-B".to_string(), "2".to_string()),
            ("X-A".to_string(), "1".to_string()),
            ("X-B".to_string(), "3".to_string()),
        ]
    );
    assert!(
        msg.render()
            .contains("Subject: \nX-B: 2\nX-A: 1\nX-B: 3\n\n")
    );
    Ok(())
}

#[test]
fn later_setters_replace_earlier_values() -> Result<(), AddressError> {
    let msg = Message::builder("a@example.com", "b@example.com")
        .subject("draft")
        .subject("final")
        .reply_to("old@example.com")
        .reply_to("new@example.com")
        .build()?;

    assert_eq!(msg.subject(), "final");
    assert_eq!(msg.reply_to(), Some("new@example.com"));
    Ok(())
}

#[test]
fn invalid_addresses_are_rejected_in_every_field() {
    let err = Message::new("not-an-address", "b@example.com").unwrap_err();
    assert_eq!(err.field(), AddressField::From);
    assert_eq!(err.address(), "not-an-address");

    let err = Message::new("a@example.com", "b@@example.com").unwrap_err();
    assert_eq!(err.field(), AddressField::To);

    let base = || Message::builder("a@example.com", "b@example.com");
    assert_eq!(
        base().to("@x").build().unwrap_err().field(),
        AddressField::To
    );
    assert_eq!(
        base().cc("x@").build().unwrap_err().field(),
        AddressField::Cc
    );
    assert_eq!(
        base().bcc("x").build().unwrap_err().field(),
        AddressField::Bcc
    );
    assert_eq!(
        base().reply_to("a@b@c").build().unwrap_err().field(),
        AddressField::ReplyTo
    );
}

#[test]
fn error_message_is_descriptive() {
    let err = Message::new("a@example.com", "nobody").unwrap_err();
    assert_eq!(
        err.to_string(),
        "invalid To address \"nobody\": must contain exactly one '@' with text on both sides"
    );
}
