//! Compose plain email messages.
//!
//! A [`Message`] always has a sender and at least one `To` recipient. Simple
//! messages are created with [`Message::new`]; messages with optional parts
//! (more recipients, `Cc`, `Bcc`, `Reply-To`, a subject, a body, or custom
//! headers) are created with [`Message::builder`].
//!
//! Every address is validated when the message is created, so a [`Message`]
//! value is always valid.
//!
//! ```
//! use mailcompose::Message;
//!
//! # fn main() -> Result<(), mailcompose::AddressError> {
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
//! # Ok(())
//! # }
//! ```

use std::error::Error;
use std::fmt;

/// A validated plain email message.
///
/// Create one with [`Message::new`] or [`Message::builder`].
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
    /// Creates a message from `from` to a single recipient `to`, with no
    /// optional parts.
    ///
    /// # Errors
    ///
    /// Returns an [`AddressError`] if either address is invalid.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Result<Self, AddressError> {
        Self::builder(from, to).build()
    }

    /// Returns a builder for a message from `from` to `to`.
    ///
    /// Use the builder to add optional parts, then call
    /// [`MessageBuilder::build`].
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
    pub fn from(&self) -> &str {
        &self.from
    }

    /// Returns the `To` recipients, in the order they were added. Never empty.
    pub fn to(&self) -> &[String] {
        &self.to
    }

    /// Returns the `Cc` recipients, in the order they were added.
    pub fn cc(&self) -> &[String] {
        &self.cc
    }

    /// Returns the `Bcc` recipients, in the order they were added.
    pub fn bcc(&self) -> &[String] {
        &self.bcc
    }

    /// Returns the `Reply-To` address, if set.
    pub fn reply_to(&self) -> Option<&str> {
        self.reply_to.as_deref()
    }

    /// Returns the subject. Empty if not set.
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Returns the plain-text body. Empty if not set.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Returns the custom headers as `(name, value)` pairs, in the order they
    /// were added.
    pub fn headers(&self) -> impl Iterator<Item = (&str, &str)> {
        self.headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// Renders the message as text.
    ///
    /// Headers appear one per line in this order: `From`, `To`, `Cc` (only if
    /// there are `Cc` recipients), `Reply-To` (only if set), `Subject`, then
    /// the custom headers in the order they were added. An empty line and the
    /// body follow. Lines end with `\n`. `Bcc` recipients never appear.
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

    /// Checks every address in the message.
    fn validate(&self) -> Result<(), AddressError> {
        std::iter::once(&self.from)
            .chain(&self.to)
            .chain(&self.cc)
            .chain(&self.bcc)
            .chain(&self.reply_to)
            .try_for_each(|address| validate_address(address))
    }
}

/// Builds a [`Message`] with optional parts.
///
/// Obtain one with [`Message::builder`]. Addresses are validated by
/// [`MessageBuilder::build`].
#[derive(Clone, Debug)]
#[must_use = "a builder does nothing until `build` is called"]
pub struct MessageBuilder {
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

    /// Adds a `Bcc` recipient. `Bcc` recipients are not rendered.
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

    /// Appends a custom header. Headers are rendered in the order they were
    /// added.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.message.headers.push((name.into(), value.into()));
        self
    }

    /// Validates every address and returns the finished message.
    ///
    /// # Errors
    ///
    /// Returns an [`AddressError`] for the first invalid address, checked in
    /// the order `From`, `To`, `Cc`, `Bcc`, `Reply-To`.
    pub fn build(self) -> Result<Message, AddressError> {
        self.message.validate()?;
        Ok(self.message)
    }
}

/// An address that does not contain exactly one `@` with text on both sides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressError {
    address: String,
}

impl AddressError {
    /// Returns the invalid address.
    pub fn address(&self) -> &str {
        &self.address
    }
}

impl fmt::Display for AddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid email address: {:?}", self.address)
    }
}

impl Error for AddressError {}

/// Accepts an address with exactly one `@` and text on both sides.
fn validate_address(address: &str) -> Result<(), AddressError> {
    match address.split_once('@') {
        Some((local, domain))
            if !local.is_empty() && !domain.is_empty() && !domain.contains('@') =>
        {
            Ok(())
        }
        _ => Err(AddressError {
            address: address.to_owned(),
        }),
    }
}

fn push_header(out: &mut String, name: &str, value: &str) {
    out.push_str(name);
    out.push_str(": ");
    out.push_str(value);
    out.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_address_accepts_one_at_with_text_on_both_sides() {
        assert!(validate_address("a@b").is_ok());
        assert!(validate_address("first.last@example.com").is_ok());
    }

    #[test]
    fn validate_address_rejects_malformed_addresses() {
        for address in ["", "@", "a", "@b", "a@", "a@b@c", "a@@b"] {
            assert_eq!(
                validate_address(address),
                Err(AddressError {
                    address: address.to_owned()
                }),
                "address {address:?}",
            );
        }
    }
}
