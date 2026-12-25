//! Tests composing and rendering messages through the public API.

use mailcompose::{Address, Error, Message};

fn addr(s: &str) -> Address {
    s.parse().unwrap()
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
fn builder_without_optional_parts_equals_new() {
    let built = Message::builder(addr("a@x.org"), addr("b@x.org"))
        .build()
        .unwrap();
    assert_eq!(built, Message::new(addr("a@x.org"), addr("b@x.org")));
}

#[test]
fn compose_message_with_all_optional_parts() -> Result<(), Error> {
    let message = Message::builder("alice@example.com".parse()?, "bob@example.com".parse()?)
        .to("dave@example.com".parse()?)
        .cc("carol@example.com".parse()?)
        .cc("erin@example.com".parse()?)
        .bcc("audit@example.com".parse()?)
        .reply_to("support@example.com".parse()?)
        .subject("Launch plan")
        .body("Hi all,\n\nthe launch is on Friday.\n")
        .header("X-Priority", "1")
        .header("X-Mailer", "mailcompose")
        .build()?;

    assert_eq!(
        message.render(),
        "From: alice@example.com\n\
         To: bob@example.com, dave@example.com\n\
         Cc: carol@example.com, erin@example.com\n\
         Reply-To: support@example.com\n\
         Subject: Launch plan\n\
         X-Priority: 1\n\
         X-Mailer: mailcompose\n\
         \n\
         Hi all,\n\nthe launch is on Friday.\n"
    );
    Ok(())
}

#[test]
fn compose_message_with_some_optional_parts() -> Result<(), Error> {
    // Reply-To and a custom header, but no Cc: the Cc line is omitted.
    let message = Message::builder("alice@example.com".parse()?, "bob@example.com".parse()?)
        .reply_to("noreply@example.com".parse()?)
        .header("X-Ticket", "1234")
        .body("Done.")
        .build()?;

    assert_eq!(
        message.render(),
        "From: alice@example.com\n\
         To: bob@example.com\n\
         Reply-To: noreply@example.com\n\
         Subject: \n\
         X-Ticket: 1234\n\
         \n\
         Done."
    );
    Ok(())
}

#[test]
fn bcc_is_kept_but_never_rendered() {
    let message = Message::builder(addr("a@x.org"), addr("b@x.org"))
        .bcc(addr("secret@x.org"))
        .build()
        .unwrap();

    assert_eq!(message.bcc(), [addr("secret@x.org")]);
    assert!(!message.render().contains("secret@x.org"));
    assert!(!message.render().contains("Bcc"));
}

#[test]
fn custom_headers_keep_insertion_order_including_duplicates() {
    let message = Message::builder(addr("a@x.org"), addr("b@x.org"))
        .header("X-B", "1")
        .header("X-A", "2")
        .header("X-B", "3")
        .build()
        .unwrap();

    let headers: Vec<_> = message.headers().collect();
    assert_eq!(headers, [("X-B", "1"), ("X-A", "2"), ("X-B", "3")]);
    assert!(message.render().contains("X-B: 1\nX-A: 2\nX-B: 3\n"));
}

#[test]
fn single_value_setters_replace_previous_value() {
    let message = Message::builder(addr("a@x.org"), addr("b@x.org"))
        .subject("first")
        .subject("second")
        .reply_to(addr("r1@x.org"))
        .reply_to(addr("r2@x.org"))
        .build()
        .unwrap();

    assert_eq!(message.subject(), "second");
    assert_eq!(message.reply_to(), Some(&addr("r2@x.org")));
}

#[test]
fn valid_addresses_are_accepted() {
    for input in ["a@b", "first.last+tag@sub.example.com", "x@localhost"] {
        let address: Address = input.parse().unwrap();
        assert_eq!(address.as_str(), input);
    }
    let address = addr("alice@example.com");
    assert_eq!(address.local_part(), "alice");
    assert_eq!(address.domain(), "example.com");
}

#[test]
fn invalid_addresses_are_rejected() {
    for input in [
        "",
        "@",
        "alice",
        "@example.com",
        "alice@",
        "a@b@c",
        "a@@b",
        "alice@example.com\nBcc: x@y",
        "a@b,c@d",
    ] {
        let err = input.parse::<Address>().unwrap_err();
        assert!(err.is_address(), "{input:?} should be an address error");
        assert!(!err.is_header());
    }
}

#[test]
fn subject_with_line_break_is_rejected() {
    let err = Message::builder(addr("a@x.org"), addr("b@x.org"))
        .subject("Hi\nBcc: leak@x.org")
        .build()
        .unwrap_err();
    assert!(err.is_subject());
}

#[test]
fn invalid_custom_headers_are_rejected() {
    let cases = [
        ("", "v"),
        ("X Bad", "v"),
        ("X:Bad", "v"),
        ("X-Ünicode", "v"),
        ("bcc", "leak@x.org"),
        ("Subject", "again"),
        ("X-Ok", "line\r\nBcc: leak@x.org"),
    ];
    for (name, value) in cases {
        let err = Message::builder(addr("a@x.org"), addr("b@x.org"))
            .header(name, value)
            .build()
            .unwrap_err();
        assert!(err.is_header(), "({name:?}, {value:?}) should be rejected");
    }
}

#[test]
fn error_message_names_the_bad_input() {
    let err = "not-an-address".parse::<Address>().unwrap_err();
    assert!(err.to_string().contains("not-an-address"));
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Address>();
    assert_send_sync::<Message>();
    assert_send_sync::<mailcompose::MessageBuilder>();
    assert_send_sync::<Error>();
}
