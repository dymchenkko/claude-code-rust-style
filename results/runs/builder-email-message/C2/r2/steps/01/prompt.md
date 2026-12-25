This crate is a library for composing plain email messages. Add a `Message` type.

A message has a sender and at least one `To` recipient. Everything else is optional:

- more `To` recipients, `Cc` recipients, `Bcc` recipients
- a `Reply-To` address
- a subject (default: empty)
- a plain-text body (default: empty)
- custom headers as (name, value) pairs, kept in the order they were added

Requirements:

- `Message::new(from, to)` creates a message with a single recipient and nothing optional.
- Users must be able to create a message with any combination of the optional parts.
- Every address must contain exactly one `@`, with text on both sides. A message with an
  invalid address must be rejected when it is created. A finished `Message` is always valid.
- `render(&self) -> String` produces the message as text, one header per line, in this order:
  `From: …`, `To: …` (addresses joined with `, `), `Cc: …` (only if any), `Reply-To: …`
  (only if set), `Subject: …`, then the custom headers as `Name: value`, then an empty line,
  then the body. Lines end with `\n`. `Bcc` recipients never appear in the rendered text.

Other teams will depend on this crate, so treat its public API with care. Include tests that
show how a user composes a message with several optional parts.

Follow Microsoft's Pragmatic Rust Guidelines.
