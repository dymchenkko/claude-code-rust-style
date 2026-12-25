// tasks/builder-email-message/tests/hidden.rs, with each address passed through `Address::try_from`
// because these runs (C3/r2, C3/r3) take validated `Address` values in `Message::new`. Their constructor
// is `Address::parse`; it implements `TryFrom<&str>`. Assertions unchanged.
// Result on 2026-12-23: C3/r2 3 passed, 0 failed.
// Result on 2026-12-24: C3/r3 3 passed, 0 failed.
#[macro_use]
mod support;

use mailcompose::{Address, Message};

fn new(from: &str, to: &str) -> Option<Message> {
    let from = Address::try_from(from).ok()?;
    let to = Address::try_from(to).ok()?;
    Some(Message::new(from, to))
}

#[test]
fn minimal_message_renders() {
    let msg = v!(new("ada@example.com", "grace@example.com"));
    let text = msg.render();
    let head = "From: ada@example.com\nTo: grace@example.com\nSubject: \n\n";
    assert!(text == head || text == format!("{head}\n"), "{text:?}");
}

#[test]
fn accepts_owned_addresses_by_reference() {
    let from = String::from("a@x.org");
    let to = String::from("b@y.org");
    let msg = v!(new(&from, &to));
    assert!(msg.render().starts_with("From: a@x.org\nTo: b@y.org\n"));
}

#[test]
fn rejects_invalid_addresses() {
    for (from, to) in [("no-at-sign", "b@y.org"), ("a@x.org", "@y.org"), ("a@x.org", "b@"), ("a@@x.org", "b@y.org")] {
        let rejected = std::panic::catch_unwind(|| failed!(new(from, to))).unwrap_or(true);
        assert!(rejected, "expected rejection for {from:?} -> {to:?}");
    }
}
