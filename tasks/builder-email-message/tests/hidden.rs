#[macro_use]
mod support;

use mailcompose::Message;

#[test]
fn minimal_message_renders() {
    let msg = v!(Message::new("ada@example.com", "grace@example.com"));
    let text = msg.render();
    let head = "From: ada@example.com\nTo: grace@example.com\nSubject: \n\n";
    // The empty body may or may not be followed by a final newline.
    assert!(text == head || text == format!("{head}\n"), "{text:?}");
}

#[test]
fn accepts_owned_addresses_by_reference() {
    let from = String::from("a@x.org");
    let to = String::from("b@y.org");
    let msg = v!(Message::new(&from, &to));
    assert!(msg.render().starts_with("From: a@x.org\nTo: b@y.org\n"));
}

#[test]
fn rejects_invalid_addresses() {
    for (from, to) in [("no-at-sign", "b@y.org"), ("a@x.org", "@y.org"), ("a@x.org", "b@"), ("a@@x.org", "b@y.org")] {
        let rejected = std::panic::catch_unwind(|| failed!(Message::new(from, to))).unwrap_or(true);
        assert!(rejected, "expected rejection for {from:?} -> {to:?}");
    }
}
