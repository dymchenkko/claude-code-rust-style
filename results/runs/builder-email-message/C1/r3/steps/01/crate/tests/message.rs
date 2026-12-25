//! Tests showing how users compose and render messages.

use mailcompose::{AddressError, Message};

#[test]
fn new_creates_minimal_message() {
    let message = Message::new("alice@example.com", "bob@example.com").unwrap();

    assert_eq!(message.from(), "alice@example.com");
    assert_eq!(message.to(), ["bob@example.com"]);
    assert!(message.cc().is_empty());
    assert!(message.bcc().is_empty());
    assert_eq!(message.reply_to(), None);
    assert_eq!(message.subject(), "");
    assert_eq!(message.body(), "");
    assert_eq!(message.headers().count(), 0);
    assert_eq!(
        message.render(),
        "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n",
    );
}

#[test]
fn builder_with_no_optional_parts_matches_new() {
    let built = Message::builder("alice@example.com", "bob@example.com")
        .build()
        .unwrap();

    assert_eq!(
        built,
        Message::new("alice@example.com", "bob@example.com").unwrap()
    );
}

#[test]
fn builder_composes_message_with_all_optional_parts() {
    let message = Message::builder("alice@example.com", "bob@example.com")
        .to("dave@example.com")
        .cc("carol@example.com")
        .cc("erin@example.com")
        .bcc("secret@example.com")
        .reply_to("replies@example.com")
        .subject("Quarterly report")
        .header("X-Priority", "1")
        .header("X-Mailer", "mailcompose")
        .body("Hi all,\nThe report is attached.\n")
        .build()
        .unwrap();

    assert_eq!(
        message.render(),
        "From: alice@example.com\n\
         To: bob@example.com, dave@example.com\n\
         Cc: carol@example.com, erin@example.com\n\
         Reply-To: replies@example.com\n\
         Subject: Quarterly report\n\
         X-Priority: 1\n\
         X-Mailer: mailcompose\n\
         \n\
         Hi all,\nThe report is attached.\n",
    );
    assert_eq!(message.bcc(), ["secret@example.com"]);
    assert_eq!(
        message.headers().collect::<Vec<_>>(),
        [("X-Priority", "1"), ("X-Mailer", "mailcompose")],
    );
}

#[test]
fn builder_composes_message_with_some_optional_parts() {
    let message = Message::builder("alice@example.com", "bob@example.com")
        .reply_to("replies@example.com")
        .header("X-Tag", "news")
        .body("Hello")
        .build()
        .unwrap();

    assert_eq!(
        message.render(),
        "From: alice@example.com\n\
         To: bob@example.com\n\
         Reply-To: replies@example.com\n\
         Subject: \n\
         X-Tag: news\n\
         \n\
         Hello",
    );
}

#[test]
fn render_omits_bcc_recipients() {
    let message = Message::builder("alice@example.com", "bob@example.com")
        .bcc("hidden@example.com")
        .build()
        .unwrap();

    let rendered = message.render();

    assert!(!rendered.contains("hidden@example.com"));
    assert!(!rendered.contains("Bcc"));
}

#[test]
fn later_subject_body_and_reply_to_replace_earlier_ones() {
    let message = Message::builder("alice@example.com", "bob@example.com")
        .subject("Draft")
        .subject("Final")
        .body("old")
        .body("new")
        .reply_to("old@example.com")
        .reply_to("new@example.com")
        .build()
        .unwrap();

    assert_eq!(message.subject(), "Final");
    assert_eq!(message.body(), "new");
    assert_eq!(message.reply_to(), Some("new@example.com"));
}

#[test]
fn new_rejects_invalid_sender_and_recipient() {
    let err = Message::new("alice", "bob@example.com").unwrap_err();
    assert_eq!(err.address(), "alice");

    let err = Message::new("alice@example.com", "bob@@example.com").unwrap_err();
    assert_eq!(err.address(), "bob@@example.com");
}

#[test]
fn build_rejects_invalid_optional_addresses() {
    let base = Message::builder("alice@example.com", "bob@example.com");
    let cases = [
        (base.clone().to("@example.com"), "@example.com"),
        (base.clone().cc("carol@"), "carol@"),
        (base.clone().bcc("a@b@c"), "a@b@c"),
        (base.clone().reply_to(""), ""),
    ];

    for (builder, bad) in cases {
        let err: AddressError = builder.build().unwrap_err();
        assert_eq!(err.address(), bad);
    }
}

#[test]
fn address_error_displays_the_address() {
    let err = Message::new("nope", "bob@example.com").unwrap_err();

    assert_eq!(err.to_string(), "invalid email address: \"nope\"");
}
