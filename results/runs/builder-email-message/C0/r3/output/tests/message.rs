use mailcompose::{Error, Message};

#[test]
fn new_creates_minimal_message() {
    let m = Message::new("alice@example.com", "bob@example.com").unwrap();
    assert_eq!(m.from(), "alice@example.com");
    assert_eq!(m.to(), ["bob@example.com"]);
    assert!(m.cc().is_empty());
    assert!(m.bcc().is_empty());
    assert_eq!(m.reply_to(), None);
    assert_eq!(m.subject(), "");
    assert_eq!(m.body(), "");
    assert_eq!(m.headers().len(), 0);
    assert_eq!(
        m.render(),
        "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n"
    );
}

#[test]
fn compose_message_with_all_optional_parts() {
    // Order of builder calls doesn't matter; output order is fixed by render.
    let m = Message::builder("alice@example.com", "bob@example.com")
        .subject("Quarterly report")
        .header("X-Priority", "1")
        .to("dave@example.com")
        .cc("carol@example.com")
        .bcc("secret@example.com")
        .cc("erin@example.com")
        .reply_to("reports@example.com")
        .header("X-Mailer", "mailcompose")
        .body("Hi all,\n\nThe report is attached.\n")
        .build()
        .unwrap();

    assert_eq!(
        m.render(),
        "From: alice@example.com\n\
         To: bob@example.com, dave@example.com\n\
         Cc: carol@example.com, erin@example.com\n\
         Reply-To: reports@example.com\n\
         Subject: Quarterly report\n\
         X-Priority: 1\n\
         X-Mailer: mailcompose\n\
         \n\
         Hi all,\n\nThe report is attached.\n"
    );
    assert_eq!(m.bcc(), ["secret@example.com"]);
    assert!(!m.render().contains("secret@example.com"));
    assert_eq!(m.to_string(), m.render());
}

#[test]
fn compose_with_some_optional_parts() {
    // Reply-To and a body, but no Cc and no custom headers.
    let m = Message::builder("alice@example.com", "bob@example.com")
        .reply_to("noreply@example.com")
        .bcc("audit@example.com")
        .body("Hello")
        .build()
        .unwrap();

    assert_eq!(
        m.render(),
        "From: alice@example.com\n\
         To: bob@example.com\n\
         Reply-To: noreply@example.com\n\
         Subject: \n\
         \n\
         Hello"
    );
}

#[test]
fn builder_can_be_assembled_conditionally() {
    let cc_list = ["carol@example.com", "dave@example.com"];
    let mut builder = Message::builder("alice@example.com", "bob@example.com");
    for cc in cc_list {
        builder = builder.cc(cc);
    }
    let m = builder.subject("Hi").build().unwrap();
    assert_eq!(m.cc(), cc_list);
}

#[test]
fn custom_headers_keep_insertion_order_including_duplicates() {
    let m = Message::builder("a@x", "b@y")
        .header("X-B", "2")
        .header("X-A", "1")
        .header("X-B", "3")
        .build()
        .unwrap();
    let headers: Vec<_> = m.headers().collect();
    assert_eq!(headers, [("X-B", "2"), ("X-A", "1"), ("X-B", "3")]);
}

#[test]
fn invalid_addresses_are_rejected() {
    for bad in ["", "plain", "@example.com", "alice@", "a@b@c", "@", "a\n@b"] {
        assert_eq!(
            Message::new(bad, "bob@example.com"),
            Err(Error::InvalidAddress(bad.to_owned())),
            "from {bad:?}"
        );
        assert_eq!(
            Message::new("alice@example.com", bad),
            Err(Error::InvalidAddress(bad.to_owned())),
            "to {bad:?}"
        );
    }
}

#[test]
fn invalid_optional_addresses_are_rejected() {
    let base = || Message::builder("alice@example.com", "bob@example.com");
    let bad = || Err(Error::InvalidAddress("nope".to_owned()));
    assert_eq!(base().to("nope").build(), bad());
    assert_eq!(base().cc("nope").build(), bad());
    assert_eq!(base().bcc("nope").build(), bad());
    assert_eq!(base().reply_to("nope").build(), bad());
}

#[test]
fn header_injection_is_rejected() {
    let base = || Message::builder("alice@example.com", "bob@example.com");
    assert_eq!(
        base().subject("Hi\nBcc: x@y").build(),
        Err(Error::InvalidHeaderValue("Subject".to_owned()))
    );
    assert_eq!(
        base().header("X-A", "1\r\nX-B: 2").build(),
        Err(Error::InvalidHeaderValue("X-A".to_owned()))
    );
    for name in ["", "X A", "X:A", "X\nA"] {
        assert_eq!(
            base().header(name, "v").build(),
            Err(Error::InvalidHeaderName(name.to_owned())),
            "{name:?}"
        );
    }
}

#[test]
fn error_display() {
    let err = Message::new("nope", "bob@example.com").unwrap_err();
    assert_eq!(err.to_string(), r#"invalid email address: "nope""#);
}
