//! Compose plain email messages.
//!
//! A [`Message`] always has a sender and at least one `To` recipient. Create a
//! minimal one with [`Message::new`], or use [`Message::builder`] to add any
//! combination of optional parts:
//!
//! ```
//! use mailcompose::Message;
//!
//! let msg = Message::builder("alice@example.com", "bob@example.com")
//!     .to("carol@example.com")
//!     .cc("dave@example.com")
//!     .bcc("audit@example.com")
//!     .reply_to("noreply@example.com")
//!     .subject("Lunch")
//!     .header("X-Priority", "1")
//!     .body("Noon?")
//!     .build()?;
//!
//! assert_eq!(
//!     msg.render(),
//!     "From: alice@example.com\n\
//!      To: bob@example.com, carol@example.com\n\
//!      Cc: dave@example.com\n\
//!      Reply-To: noreply@example.com\n\
//!      Subject: Lunch\n\
//!      X-Priority: 1\n\
//!      \n\
//!      Noon?",
//! );
//! # Ok::<(), mailcompose::Error>(())
//! ```

use std::fmt;

/// Which part of a message an address was supplied for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AddressField {
    From,
    To,
    Cc,
    Bcc,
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

/// Error returned when a message cannot be created.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// An address does not contain exactly one `@` with text on both sides.
    InvalidAddress {
        /// The field the address was given for.
        field: AddressField,
        /// The offending address, as supplied.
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

fn is_valid_address(address: &str) -> bool {
    match address.split_once('@') {
        Some((local, domain)) => !local.is_empty() && !domain.is_empty() && !domain.contains('@'),
        None => false,
    }
}

fn check(field: AddressField, address: &str) -> Result<(), Error> {
    if is_valid_address(address) {
        Ok(())
    } else {
        Err(Error::InvalidAddress {
            field,
            address: address.to_owned(),
        })
    }
}

/// A validated plain email message.
///
/// Every `Message` has a valid sender and at least one valid `To` recipient;
/// all of its addresses are valid. Construct one with [`Message::new`] or
/// [`Message::builder`].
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
    /// Creates a message from `from` to a single recipient `to`, with no
    /// optional parts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidAddress`] if either address is invalid.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Result<Message, Error> {
        Message::builder(from, to).build()
    }

    /// Starts building a message from `from` to `to`. Add optional parts on
    /// the returned [`MessageBuilder`], then call [`MessageBuilder::build`].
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

    /// The sender address.
    pub fn from(&self) -> &str {
        &self.from
    }

    /// The `To` recipients, in the order added. Never empty.
    pub fn to(&self) -> &[String] {
        &self.to
    }

    /// The `Cc` recipients, in the order added.
    pub fn cc(&self) -> &[String] {
        &self.cc
    }

    /// The `Bcc` recipients, in the order added. These are never rendered.
    pub fn bcc(&self) -> &[String] {
        &self.bcc
    }

    /// The `Reply-To` address, if set.
    pub fn reply_to(&self) -> Option<&str> {
        self.reply_to.as_deref()
    }

    /// The subject; empty if not set.
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// The plain-text body; empty if not set.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Custom headers as `(name, value)` pairs, in the order added.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Renders the message as text.
    ///
    /// Headers appear one per line, each ending in `\n`, in this order:
    /// `From`, `To`, `Cc` (only if any), `Reply-To` (only if set), `Subject`,
    /// then custom headers in insertion order. An empty line follows, then
    /// the body. `Bcc` recipients are never included.
    pub fn render(&self) -> String {
        let mut out = String::new();
        let mut line = |name: &str, value: &str| {
            out.push_str(name);
            out.push_str(": ");
            out.push_str(value);
            out.push('\n');
        };
        line("From", &self.from);
        line("To", &self.to.join(", "));
        if !self.cc.is_empty() {
            line("Cc", &self.cc.join(", "));
        }
        if let Some(reply_to) = &self.reply_to {
            line("Reply-To", reply_to);
        }
        line("Subject", &self.subject);
        for (name, value) in &self.headers {
            line(name, value);
        }
        out.push('\n');
        out.push_str(&self.body);
        out
    }
}

/// Builder for a [`Message`] with optional parts.
///
/// Created by [`Message::builder`]. Addresses are validated when
/// [`build`](MessageBuilder::build) is called.
#[derive(Debug, Clone)]
#[must_use = "a MessageBuilder does nothing until `build` is called"]
pub struct MessageBuilder {
    message: Message,
}

impl MessageBuilder {
    /// Adds another `To` recipient.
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

    /// Appends a custom header. Headers render in the order they were added.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.message.headers.push((name.into(), value.into()));
        self
    }

    /// Validates every address and returns the finished [`Message`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidAddress`] for the first invalid address found,
    /// checking `From`, `To`, `Cc`, `Bcc`, then `Reply-To`.
    pub fn build(self) -> Result<Message, Error> {
        let m = &self.message;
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
        Ok(self.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_validation() {
        for ok in ["a@b", "first.last@example.com", "x y@z"] {
            assert!(is_valid_address(ok), "{ok}");
        }
        for bad in ["", "@", "a@", "@b", "ab", "a@b@c", "a@@b"] {
            assert!(!is_valid_address(bad), "{bad}");
        }
    }
}
