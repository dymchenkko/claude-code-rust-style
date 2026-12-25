//! Composing and rendering messages.

use mailcompose::{Address, Message};

fn addr(s: &str) -> Address {
    Address::parse(s).unwrap()
}

#[test]
fn new_renders_only_required_headers() {
    let message = Message::new(addr("alice@example.com"), addr("bob@example.com"));
    assert_eq!(
        message.render(),
        "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n"
    );
    assert!(message.cc().is_empty());
    assert!(message.bcc().is_empty());
    assert_eq!(message.reply_to(), None);
    assert_eq!(message.headers().len(), 0);
}

#[test]
fn builder_without_options_matches_new() {
    let built = Message::builder(addr("a@x"), addr("b@x")).build().unwrap();
    assert_eq!(built, Message::new(addr("a@x"), addr("b@x")));
}

#[test]
fn composes_message_with_every_optional_part() {
    let message = Message::builder(addr("alice@example.com"), addr("bob@example.com"))
        .to(addr("carol@example.com"))
        .cc(addr("dave@example.com"))
        .cc(addr("erin@example.com"))
        .bcc(addr("audit@example.com"))
        .reply_to(addr("team@example.com"))
        .subject("Quarterly report")
        .header("X-Priority", "1")
        .header("X-Mailer", "mailcompose")
        .body("Hi all,\n\nThe report is attached.\n")
        .build()
        .unwrap();

    assert_eq!(
        message.render(),
        "From: alice@example.com\n\
         To: bob@example.com, carol@example.com\n\
         Cc: dave@example.com, erin@example.com\n\
         Reply-To: team@example.com\n\
         Subject: Quarterly report\n\
         X-Priority: 1\n\
         X-Mailer: mailcompose\n\
         \n\
         Hi all,\n\nThe report is attached.\n"
    );
    assert_eq!(message.bcc(), [addr("audit@example.com")]);
}

#[test]
fn header_order_does_not_depend_on_setter_order() {
    let message = Message::builder(addr("a@x"), addr("b@x"))
        .header("X-Tag", "t")
        .body("body")
        .subject("s")
        .reply_to(addr("r@x"))
        .cc(addr("c@x"))
        .build()
        .unwrap();

    assert_eq!(
        message.render(),
        "From: a@x\nTo: b@x\nCc: c@x\nReply-To: r@x\nSubject: s\nX-Tag: t\n\nbody"
    );
}

#[test]
fn reply_to_without_cc() {
    let message = Message::builder(addr("a@x"), addr("b@x"))
        .reply_to(addr("r@x"))
        .build()
        .unwrap();
    assert_eq!(
        message.render(),
        "From: a@x\nTo: b@x\nReply-To: r@x\nSubject: \n\n"
    );
}

#[test]
fn bcc_only_recipients_are_not_rendered() {
    let message = Message::builder(addr("a@x"), addr("b@x"))
        .bcc(addr("hidden1@x"))
        .bcc(addr("hidden2@x"))
        .build()
        .unwrap();
    let text = message.render();
    assert!(!text.contains("hidden"));
    assert!(!text.contains("Bcc"));
    assert_eq!(message.bcc().len(), 2);
}

#[test]
fn custom_headers_keep_insertion_order_and_duplicates() {
    let message = Message::builder(addr("a@x"), addr("b@x"))
        .header("X-B", "2")
        .header("X-A", "1")
        .header("X-B", "3")
        .build()
        .unwrap();
    let headers: Vec<_> = message.headers().collect();
    assert_eq!(headers, [("X-B", "2"), ("X-A", "1"), ("X-B", "3")]);
    assert!(message.render().contains("X-B: 2\nX-A: 1\nX-B: 3\n\n"));
}

#[test]
fn later_subject_body_and_reply_to_replace_earlier() {
    let message = Message::builder(addr("a@x"), addr("b@x"))
        .subject("first")
        .subject("second")
        .body("old")
        .body("new")
        .reply_to(addr("r1@x"))
        .reply_to(addr("r2@x"))
        .build()
        .unwrap();
    assert_eq!(message.subject(), "second");
    assert_eq!(message.body(), "new");
    assert_eq!(message.reply_to(), Some(&addr("r2@x")));
}

#[test]
fn display_matches_render() {
    let message = Message::builder(addr("a@x"), addr("b@x"))
        .subject("hi")
        .build()
        .unwrap();
    assert_eq!(message.to_string(), message.render());
}

#[test]
fn rejects_subject_with_line_break() {
    for subject in ["a\nBcc: x@y", "a\rb"] {
        let err = Message::builder(addr("a@x"), addr("b@x"))
            .subject(subject)
            .build()
            .unwrap_err();
        assert!(err.is_line_break());
        assert_eq!(err.name(), "Subject");
    }
}

#[test]
fn rejects_header_value_with_line_break() {
    let err = Message::builder(addr("a@x"), addr("b@x"))
        .header("X-Note", "one\ntwo")
        .build()
        .unwrap_err();
    assert!(err.is_line_break());
    assert_eq!(err.name(), "X-Note");
}

#[test]
fn rejects_malformed_header_names() {
    for name in ["", "X Note", "X:Note", "X-Nöte", "X-Note\n"] {
        let err = Message::builder(addr("a@x"), addr("b@x"))
            .header(name, "v")
            .build()
            .unwrap_err();
        assert!(err.is_invalid_name(), "{name:?} should be an invalid name");
    }
}

#[test]
fn rejects_headers_the_message_manages() {
    for name in ["From", "to", "CC", "Bcc", "reply-to", "SUBJECT"] {
        let err = Message::builder(addr("a@x"), addr("b@x"))
            .header(name, "v@x")
            .build()
            .unwrap_err();
        assert!(err.is_reserved(), "{name:?} should be reserved");
    }
}
