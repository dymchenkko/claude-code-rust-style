//! Compose plain email messages.
//!
//! A [`Message`] has a sender, at least one `To` recipient, and optional
//! `Cc`/`Bcc` recipients, `Reply-To` address, subject, body, and custom
//! headers. Simple messages are created with [`Message::new`]; anything else
//! is composed with [`Message::builder`]:
//!
//! ```
//! use mailcompose::Message;
//!
//! let message = Message::builder("alice@example.com", "bob@example.com")
//!     .cc("carol@example.com")
//!     .subject("Lunch")
//!     .body("Noon?")
//!     .build()?;
//!
//! assert_eq!(
//!     message.render(),
//!     "From: alice@example.com\n\
//!      To: bob@example.com\n\
//!      Cc: carol@example.com\n\
//!      Subject: Lunch\n\
//!      \n\
//!      Noon?",
//! );
//! # Ok::<(), mailcompose::Error>(())
//! ```
//!
//! Every address is validated when the message is built, so a [`Message`]
//! value is always valid.

use std::fmt;

/// A validated plain-text email message.
///
/// Construct one with [`Message::new`] or [`Message::builder`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    from: String,
    to: Vec<String>,
    cc: Vec<String>,
    bcc: Vec<String>,
    reply_to: Option<String>,
    subject: String,
    body: String,
    headers: Vec<(String, String)>,
}

impl Message {
    /// Creates a message from `from` to a single recipient `to`, with an
    /// empty subject and body and no optional parts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidAddress`] if either address is invalid.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Result<Self, Error> {
        Self::builder(from, to).build()
    }

    /// Starts composing a message from `from` to the recipient `to`.
    ///
    /// Addresses are not validated until [`MessageBuilder::build`] is called.
    pub fn builder(from: impl Into<String>, to: impl Into<String>) -> MessageBuilder {
        MessageBuilder {
            message: Message {
                from: from.into(),
                to: vec![to.into()],
                cc: Vec::new(),
                bcc: Vec::new(),
                reply_to: None,
                subject: String::new(),
                body: String::new(),
                headers: Vec::new(),
            },
        }
    }

    /// Returns the sender address.
    #[must_use]
    pub fn from(&self) -> &str {
        &self.from
    }

    /// Returns the `To` recipients. Never empty.
    #[must_use]
    pub fn to(&self) -> &[String] {
        &self.to
    }

    /// Returns the `Cc` recipients.
    #[must_use]
    pub fn cc(&self) -> &[String] {
        &self.cc
    }

    /// Returns the `Bcc` recipients.
    ///
    /// These are needed for delivery but never appear in [`Message::render`].
    #[must_use]
    pub fn bcc(&self) -> &[String] {
        &self.bcc
    }

    /// Returns the `Reply-To` address, if set.
    #[must_use]
    pub fn reply_to(&self) -> Option<&str> {
        self.reply_to.as_deref()
    }

    /// Returns the subject, which is empty if none was set.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Returns the body, which is empty if none was set.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Returns the custom headers as `(name, value)` pairs, in the order they
    /// were added.
    #[must_use]
    pub fn headers(&self) -> impl ExactSizeIterator<Item = (&str, &str)> + '_ {
        self.headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// Renders the message as text.
    ///
    /// Headers appear one per line in this order: `From`, `To`, `Cc` (only if
    /// there are `Cc` recipients), `Reply-To` (only if set), `Subject`, then
    /// the custom headers in insertion order. An empty line follows, then the
    /// body. Lines end with `\n`. `Bcc` recipients are never rendered.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::new();
        push_header(&mut out, "From", &self.from);
        push_header(&mut out, "To", &self.to.join(", "));
        if !self.cc.is_empty() {
            push_header(&mut out, "Cc", &self.cc.join(", "));
        }
        if let Some(reply_to) = &self.reply_to {
            push_header(&mut out, "Reply-To", reply_to);
        }
        push_header(&mut out, "Subject", &self.subject);
        for (name, value) in &self.headers {
            push_header(&mut out, name, value);
        }
        out.push('\n');
        out.push_str(&self.body);
        out
    }
}

fn push_header(out: &mut String, name: &str, value: &str) {
    out.push_str(name);
    out.push_str(": ");
    out.push_str(value);
    out.push('\n');
}

/// Composes a [`Message`] with optional parts.
///
/// Created by [`Message::builder`]. Each method consumes and returns the
/// builder so calls can be chained; finish with [`MessageBuilder::build`].
#[derive(Clone, Debug)]
#[must_use = "a builder does nothing until `build` is called"]
pub struct MessageBuilder {
    // Holds the unvalidated message; validity is checked only in `build`.
    message: Message,
}

impl MessageBuilder {
    /// Adds a `To` recipient.
    pub fn to(mut self, address: impl Into<String>) -> Self {
        self.message.to.push(address.into());
        self
    }

    /// Adds a `Cc` recipient.
    pub fn cc(mut self, address: impl Into<String>) -> Self {
        self.message.cc.push(address.into());
        self
    }

    /// Adds a `Bcc` recipient.
    pub fn bcc(mut self, address: impl Into<String>) -> Self {
        self.message.bcc.push(address.into());
        self
    }

    /// Sets the `Reply-To` address, replacing any previous one.
    pub fn reply_to(mut self, address: impl Into<String>) -> Self {
        self.message.reply_to = Some(address.into());
        self
    }

    /// Sets the subject, replacing any previous one.
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.message.subject = subject.into();
        self
    }

    /// Sets the plain-text body, replacing any previous one.
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.message.body = body.into();
        self
    }

    /// Appends a custom header. Headers are rendered in the order added.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.message.headers.push((name.into(), value.into()));
        self
    }

    /// Validates every address and returns the finished message.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidAddress`] for the first invalid address, checked
    /// in the order `From`, `To`, `Cc`, `Bcc`, `Reply-To`.
    pub fn build(self) -> Result<Message, Error> {
        let m = &self.message;
        check_address(AddressField::From, &m.from)?;
        for address in &m.to {
            check_address(AddressField::To, address)?;
        }
        for address in &m.cc {
            check_address(AddressField::Cc, address)?;
        }
        for address in &m.bcc {
            check_address(AddressField::Bcc, address)?;
        }
        if let Some(address) = &m.reply_to {
            check_address(AddressField::ReplyTo, address)?;
        }
        Ok(self.message)
    }
}

/// Returns an error unless `address` has exactly one `@` with text on both
/// sides.
fn check_address(field: AddressField, address: &str) -> Result<(), Error> {
    let valid = match address.split_once('@') {
        Some((local, domain)) => !local.is_empty() && !domain.is_empty() && !domain.contains('@'),
        None => false,
    };
    if valid {
        Ok(())
    } else {
        Err(Error::InvalidAddress {
            field,
            address: address.to_owned(),
        })
    }
}

/// The header field an address belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AddressField {
    /// The `From` sender.
    From,
    /// A `To` recipient.
    To,
    /// A `Cc` recipient.
    Cc,
    /// A `Bcc` recipient.
    Bcc,
    /// The `Reply-To` address.
    ReplyTo,
}

impl fmt::Display for AddressField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            AddressField::From => "From",
            AddressField::To => "To",
            AddressField::Cc => "Cc",
            AddressField::Bcc => "Bcc",
            AddressField::ReplyTo => "Reply-To",
        })
    }
}

/// An error from building a [`Message`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// An address does not contain exactly one `@` with text on both sides.
    #[non_exhaustive]
    InvalidAddress {
        /// The field the address was given for.
        field: AddressField,
        /// The rejected address.
        address: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidAddress { field, address } => {
                write!(f, "invalid {field} address: {address:?}")
            }
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    fn invalid(field: AddressField, address: &str) -> Error {
        Error::InvalidAddress {
            field,
            address: address.to_owned(),
        }
    }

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
        assert_eq!(message.headers().len(), 0);
        assert_eq!(
            message.render(),
            "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n"
        );
    }

    #[test]
    fn builder_composes_every_optional_part() {
        let message = Message::builder("alice@example.com", "bob@example.com")
            .to("dave@example.com")
            .cc("carol@example.com")
            .cc("erin@example.com")
            .bcc("secret@example.com")
            .reply_to("replies@example.com")
            .subject("Quarterly report")
            .header("X-Priority", "1")
            .header("X-Mailer", "mailcompose")
            .body("Please see the attached numbers.\nThanks!")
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
             Please see the attached numbers.\nThanks!"
        );
        assert_eq!(message.bcc(), ["secret@example.com"]);
    }

    #[test]
    fn builder_composes_a_few_optional_parts() {
        let message = Message::builder("alice@example.com", "bob@example.com")
            .reply_to("noreply@example.com")
            .header("X-Tag", "a")
            .build()
            .unwrap();

        assert_eq!(
            message.render(),
            "From: alice@example.com\n\
             To: bob@example.com\n\
             Reply-To: noreply@example.com\n\
             Subject: \n\
             X-Tag: a\n\
             \n"
        );
    }

    #[test]
    fn custom_headers_keep_insertion_order() {
        let message = Message::builder("a@x", "b@x")
            .header("Z", "1")
            .header("A", "2")
            .header("Z", "3")
            .build()
            .unwrap();

        let headers: Vec<_> = message.headers().collect();
        assert_eq!(headers, [("Z", "1"), ("A", "2"), ("Z", "3")]);
        assert!(message.render().contains("Z: 1\nA: 2\nZ: 3\n"));
    }

    #[test]
    fn bcc_is_never_rendered() {
        let message = Message::builder("a@x", "b@x")
            .bcc("hidden@x")
            .build()
            .unwrap();

        assert!(!message.render().contains("hidden"));
        assert!(!message.render().contains("Bcc"));
    }

    #[test]
    fn later_settings_replace_earlier_ones() {
        let message = Message::builder("a@x", "b@x")
            .subject("first")
            .subject("second")
            .reply_to("r1@x")
            .reply_to("r2@x")
            .build()
            .unwrap();

        assert_eq!(message.subject(), "second");
        assert_eq!(message.reply_to(), Some("r2@x"));
    }

    #[test]
    fn rejects_malformed_addresses() {
        for address in ["", "@", "plain", "@example.com", "alice@", "a@b@c"] {
            assert_eq!(
                Message::new(address, "bob@example.com"),
                Err(invalid(AddressField::From, address)),
                "address {address:?}",
            );
        }
    }

    #[test]
    fn rejects_invalid_address_in_every_field() {
        let base = || Message::builder("a@x", "b@x");

        assert_eq!(
            Message::new("a@x", "bad").unwrap_err(),
            invalid(AddressField::To, "bad")
        );
        assert_eq!(
            base().to("bad").build().unwrap_err(),
            invalid(AddressField::To, "bad")
        );
        assert_eq!(
            base().cc("bad").build().unwrap_err(),
            invalid(AddressField::Cc, "bad")
        );
        assert_eq!(
            base().bcc("bad").build().unwrap_err(),
            invalid(AddressField::Bcc, "bad")
        );
        assert_eq!(
            base().reply_to("bad").build().unwrap_err(),
            invalid(AddressField::ReplyTo, "bad")
        );
    }

    #[test]
    fn error_message_names_field_and_address() {
        let err = Message::builder("a@x", "b@x")
            .reply_to("nope")
            .build()
            .unwrap_err();

        assert_eq!(err.to_string(), r#"invalid Reply-To address: "nope""#);
    }
}
