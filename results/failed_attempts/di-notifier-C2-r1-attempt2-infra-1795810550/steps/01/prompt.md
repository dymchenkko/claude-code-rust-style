This crate is a library that sends operational alerts. `src/transport.rs` (don't change it)
defines the `Transport` trait. Users implement it for email, chat, SMS and so on.

Add a `Notifier`:

- `Notifier::new(transport)` takes ownership of the transport, for example
  `Notifier::new(EmailTransport::new(...))`.
- `notify(&self, recipient, message)` sends `message` to `recipient` through the transport.
  Recipients and messages are strings. If the same (recipient, message) pair was already sent
  successfully by this notifier, it's skipped and counts as success. If the transport fails,
  retry once, and report the failure to the caller if the retry fails too.
- `sent_count(&self) -> usize` is the number of messages actually delivered.

`notify` is called from several threads. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
