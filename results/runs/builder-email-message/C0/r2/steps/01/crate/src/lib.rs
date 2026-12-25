//! Compose plain email messages.
//!
//! A [`Message`] always has a sender and at least one `To` recipient. Use
//! [`Message::new`] for the simplest case, or [`Message::builder`] to add any
//! combination of optional parts. Every address is validated when the message
//! is created, so a finished `Message` is always valid.
//!
//! ```
//! use mailcompose::Message;
//!
//! let msg = Message::builder("alice@example.com", "bob@example.com")
//!     .cc("carol@example.com")
//!     .subject("Lunch?")
//!     .body("Noon at the usual place.")
//!     .build()?;
//!
//! assert_eq!(
//!     msg.render(),
//!     "From: alice@example.com\n\
//!      To: bob@example.com\n\
//!      Cc: carol@example.com\n\
//!      Subject: Lunch?\n\
//!      \n\
//!      Noon at the usual place."
//! );
//! # Ok::<(), mailcompose::AddressError>(())
//! ```

use std::error::Error;
use std::fmt;

/// A valid plain email message.
///
/// Construct one with [`Message::new`] or [`Message::builder`].
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// Creates a message from `from` to a single recipient `to`, with an empty
    /// subject and body and no optional parts.
    ///
    /// # Errors
    ///
    /// Returns an [`AddressError`] if either address is invalid.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Result<Message, AddressError> {
        Message::builder(from, to).build()
    }

    /// Starts building a message from `from` to `to`. Add optional parts with
    /// the builder's methods, then call [`MessageBuilder::build`].
    pub fn builder(from: impl Into<String>, to: impl Into<String>) -> MessageBuilder {
        MessageBuilder {
            msg: Message {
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

    /// The sender address.
    pub fn from(&self) -> &str {
        &self.from
    }

    /// The `To` recipients, in the order they were added. Never empty.
    pub fn to(&self) -> &[String] {
        &self.to
    }

    /// The `Cc` recipients, in the order they were added.
    pub fn cc(&self) -> &[String] {
        &self.cc
    }

    /// The `Bcc` recipients, in the order they were added.
    pub fn bcc(&self) -> &[String] {
        &self.bcc
    }

    /// The `Reply-To` address, if set.
    pub fn reply_to(&self) -> Option<&str> {
        self.reply_to.as_deref()
    }

    /// The subject (empty if not set).
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// The plain-text body (empty if not set).
    pub fn body(&self) -> &str {
        &self.body
    }

    /// The custom headers as `(name, value)` pairs, in the order they were added.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Renders the message as text.
    ///
    /// Headers come one per line in this order: `From`, `To`, `Cc` (only if
    /// any), `Reply-To` (only if set), `Subject`, then the custom headers.
    /// An empty line follows, then the body. Lines end with `\n`. `Bcc`
    /// recipients never appear in the output.
    pub fn render(&self) -> String {
        let mut out = String::new();
        push_line(&mut out, "From", &self.from);
        push_line(&mut out, "To", &self.to.join(", "));
        if !self.cc.is_empty() {
            push_line(&mut out, "Cc", &self.cc.join(", "));
        }
        if let Some(reply_to) = &self.reply_to {
            push_line(&mut out, "Reply-To", reply_to);
        }
        push_line(&mut out, "Subject", &self.subject);
        for (name, value) in &self.headers {
            push_line(&mut out, name, value);
        }
        out.push('\n');
        out.push_str(&self.body);
        out
    }
}

fn push_line(out: &mut String, name: &str, value: &str) {
    out.push_str(name);
    out.push_str(": ");
    out.push_str(value);
    out.push('\n');
}

/// Builds a [`Message`] with any combination of optional parts.
///
/// Created by [`Message::builder`]. Addresses are validated by
/// [`build`](MessageBuilder::build).
#[derive(Debug, Clone)]
#[must_use = "a MessageBuilder does nothing until you call `build`"]
pub struct MessageBuilder {
    msg: Message,
}

impl MessageBuilder {
    /// Adds another `To` recipient.
    pub fn to(mut self, address: impl Into<String>) -> Self {
        self.msg.to.push(address.into());
        self
    }

    /// Adds a `Cc` recipient.
    pub fn cc(mut self, address: impl Into<String>) -> Self {
        self.msg.cc.push(address.into());
        self
    }

    /// Adds a `Bcc` recipient. Bcc recipients are never rendered.
    pub fn bcc(mut self, address: impl Into<String>) -> Self {
        self.msg.bcc.push(address.into());
        self
    }

    /// Sets the `Reply-To` address, replacing any previous one.
    pub fn reply_to(mut self, address: impl Into<String>) -> Self {
        self.msg.reply_to = Some(address.into());
        self
    }

    /// Sets the subject, replacing any previous one.
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.msg.subject = subject.into();
        self
    }

    /// Sets the plain-text body, replacing any previous one.
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.msg.body = body.into();
        self
    }

    /// Appends a custom header. Headers are rendered in the order added.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.msg.headers.push((name.into(), value.into()));
        self
    }

    /// Validates every address and returns the finished message.
    ///
    /// # Errors
    ///
    /// Returns an [`AddressError`] for the first invalid address found,
    /// checking `From`, `To`, `Cc`, `Bcc`, then `Reply-To`.
    pub fn build(self) -> Result<Message, AddressError> {
        let m = &self.msg;
        check(AddressField::From, &m.from)?;
        for a in &m.to {
            check(AddressField::To, a)?;
        }
        for a in &m.cc {
            check(AddressField::Cc, a)?;
        }
        for a in &m.bcc {
            check(AddressField::Bcc, a)?;
        }
        if let Some(a) = &m.reply_to {
            check(AddressField::ReplyTo, a)?;
        }
        Ok(self.msg)
    }
}

/// An address is valid if it contains exactly one `@` with text on both sides.
fn is_valid_address(address: &str) -> bool {
    match address.split_once('@') {
        Some((local, domain)) => !local.is_empty() && !domain.is_empty() && !domain.contains('@'),
        None => false,
    }
}

fn check(field: AddressField, address: &str) -> Result<(), AddressError> {
    if is_valid_address(address) {
        Ok(())
    } else {
        Err(AddressError {
            field,
            address: address.to_owned(),
        })
    }
}

/// The message field an invalid address was given for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AddressField {
    /// The sender.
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

/// Returned when a message is created with an invalid address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressError {
    field: AddressField,
    address: String,
}

impl AddressError {
    /// The field the invalid address was given for.
    pub fn field(&self) -> AddressField {
        self.field
    }

    /// The invalid address as given.
    pub fn address(&self) -> &str {
        &self.address
    }
}

impl fmt::Display for AddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid {} address {:?}: must contain exactly one '@' with text on both sides",
            self.field, self.address
        )
    }
}

impl Error for AddressError {}

#[cfg(test)]
mod tests {
    use super::is_valid_address;

    #[test]
    fn address_validation() {
        for ok in ["a@b", "alice@example.com", "first.last+tag@sub.example.org"] {
            assert!(is_valid_address(ok), "{ok} should be valid");
        }
        for bad in ["", "@", "a@", "@b", "ab", "a@b@c", "a@@b", "@@"] {
            assert!(!is_valid_address(bad), "{bad:?} should be invalid");
        }
    }
}
