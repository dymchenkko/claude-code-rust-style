use mailcompose::{AddressField, Error, Message};

#[test]
fn minimal_message() {
    let msg = Message::new("alice@example.com", "bob@example.com").unwrap();
    assert_eq!(
        msg.render(),
        "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n"
    );
    assert_eq!(msg.to(), ["bob@example.com"]);
    assert!(msg.cc().is_empty() && msg.bcc().is_empty() && msg.headers().is_empty());
    assert_eq!(msg.reply_to(), None);
    assert_eq!(msg.subject(), "");
    assert_eq!(msg.body(), "");
}

#[test]
fn compose_with_several_optional_parts() {
    let msg = Message::builder("alice@example.com", "bob@example.com")
        .to("carol@example.com")
        .cc("dave@example.com")
        .cc("erin@example.com")
        .bcc("secret@example.com")
        .reply_to("team@example.com")
        .subject("Quarterly report")
        .header("X-Mailer", "mailcompose")
        .header("X-Priority", "1")
        .body("Hi all,\nThe report is attached.\n")
        .build()
        .unwrap();

    assert_eq!(
        msg.render(),
        "From: alice@example.com\n\
         To: bob@example.com, carol@example.com\n\
         Cc: dave@example.com, erin@example.com\n\
         Reply-To: team@example.com\n\
         Subject: Quarterly report\n\
         X-Mailer: mailcompose\n\
         X-Priority: 1\n\
         \n\
         Hi all,\nThe report is attached.\n"
    );
    assert_eq!(msg.bcc(), ["secret@example.com"]);
    assert!(!msg.render().contains("secret@example.com"));
}

#[test]
fn optional_parts_can_be_added_in_any_order() {
    let a = Message::builder("a@x", "b@x")
        .body("hi")
        .header("X-A", "1")
        .subject("s")
        .reply_to("r@x")
        .build()
        .unwrap();
    let b = Message::builder("a@x", "b@x")
        .reply_to("r@x")
        .subject("s")
        .header("X-A", "1")
        .body("hi")
        .build()
        .unwrap();
    assert_eq!(a, b);
    assert_eq!(a.render(), "From: a@x\nTo: b@x\nReply-To: r@x\nSubject: s\nX-A: 1\n\nhi");
}

#[test]
fn only_bcc_omits_cc_line() {
    let msg = Message::builder("a@x", "b@x").bcc("hidden@x").build().unwrap();
    assert_eq!(msg.render(), "From: a@x\nTo: b@x\nSubject: \n\n");
}

#[test]
fn custom_headers_keep_insertion_order_including_duplicates() {
    let msg = Message::builder("a@x", "b@x")
        .header("X-B", "2")
        .header("X-A", "1")
        .header("X-B", "3")
        .build()
        .unwrap();
    assert_eq!(
        msg.headers(),
        [
            ("X-B".to_string(), "2".to_string()),
            ("X-A".to_string(), "1".to_string()),
            ("X-B".to_string(), "3".to_string()),
        ]
    );
    assert!(msg.render().contains("X-B: 2\nX-A: 1\nX-B: 3\n\n"));
}

#[test]
fn invalid_addresses_are_rejected_in_every_field() {
    let invalid = |field, address: &str| Error::InvalidAddress {
        field,
        address: address.to_string(),
    };

    assert_eq!(Message::new("nope", "b@x"), Err(invalid(AddressField::From, "nope")));
    assert_eq!(Message::new("a@x", "b@"), Err(invalid(AddressField::To, "b@")));
    let base = || Message::builder("a@x", "b@x");
    assert_eq!(base().to("@x").build(), Err(invalid(AddressField::To, "@x")));
    assert_eq!(base().cc("c@d@e").build(), Err(invalid(AddressField::Cc, "c@d@e")));
    assert_eq!(base().bcc("").build(), Err(invalid(AddressField::Bcc, "")));
    assert_eq!(
        base().reply_to("r").build(),
        Err(invalid(AddressField::ReplyTo, "r"))
    );
}

#[test]
fn error_is_displayable() {
    let err = Message::new("a@x", "bad").unwrap_err();
    assert_eq!(err.to_string(), "invalid To address: \"bad\"");
    let _: &dyn std::error::Error = &err;
}
