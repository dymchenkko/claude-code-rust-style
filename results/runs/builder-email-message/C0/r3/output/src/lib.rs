//! Compose plain email messages.
//!
//! A [`Message`] always has a sender and at least one `To` recipient. Simple
//! messages can be created with [`Message::new`]; anything with optional parts
//! is composed with a [`MessageBuilder`], obtained from [`Message::builder`].
//!
//! All validation happens when the message is created, so a [`Message`] value
//! is always valid and [`Message::render`] cannot fail.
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

use std::fmt;

/// A valid plain-text email message.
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
    /// Creates a message from `from` to a single `to` recipient, with an empty
    /// subject, an empty body and no optional parts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidAddress`] if either address is invalid.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Result<Self, Error> {
        Self::builder(from, to).build()
    }

    /// Starts composing a message from `from` to a first `to` recipient.
    ///
    /// Nothing is validated until [`MessageBuilder::build`] is called.
    pub fn builder(from: impl Into<String>, to: impl Into<String>) -> MessageBuilder {
        MessageBuilder {
            from: from.into(),
            to: vec![to.into()],
            cc: Vec::new(),
            bcc: Vec::new(),
            reply_to: None,
            subject: String::new(),
            body: String::new(),
            headers: Vec::new(),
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
    ///
    /// These are never included in [`Message::render`].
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
    pub fn headers(&self) -> impl ExactSizeIterator<Item = (&str, &str)> {
        self.headers.iter().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    /// Renders the message as text.
    ///
    /// Headers come one per line in this order: `From`, `To`, `Cc` (only if
    /// there are any), `Reply-To` (only if set), `Subject`, then the custom
    /// headers in the order they were added. An empty line separates the
    /// headers from the body. Lines end with `\n`. `Bcc` recipients are never
    /// rendered.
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

impl fmt::Display for Message {
    /// Same output as [`Message::render`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render())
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
/// Obtained from [`Message::builder`]. Every method can be called in any order
/// and any number of times; methods that add recipients or headers append,
/// methods that set a single value replace the previous one. Validation is
/// deferred to [`MessageBuilder::build`].
#[derive(Debug, Clone)]
#[must_use = "a builder does nothing until `build` is called"]
pub struct MessageBuilder {
    from: String,
    to: Vec<String>,
    cc: Vec<String>,
    bcc: Vec<String>,
    reply_to: Option<String>,
    subject: String,
    body: String,
    headers: Vec<(String, String)>,
}

impl MessageBuilder {
    /// Adds a `To` recipient.
    pub fn to(mut self, address: impl Into<String>) -> Self {
        self.to.push(address.into());
        self
    }

    /// Adds a `Cc` recipient.
    pub fn cc(mut self, address: impl Into<String>) -> Self {
        self.cc.push(address.into());
        self
    }

    /// Adds a `Bcc` recipient. `Bcc` recipients are never rendered.
    pub fn bcc(mut self, address: impl Into<String>) -> Self {
        self.bcc.push(address.into());
        self
    }

    /// Sets the `Reply-To` address.
    pub fn reply_to(mut self, address: impl Into<String>) -> Self {
        self.reply_to = Some(address.into());
        self
    }

    /// Sets the subject.
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = subject.into();
        self
    }

    /// Sets the plain-text body.
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = body.into();
        self
    }

    /// Appends a custom header. Headers are rendered in the order they were added.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Validates the parts and creates the [`Message`].
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidAddress`] if any address does not contain exactly one
    ///   `@` with text on both sides, or contains a line break.
    /// - [`Error::InvalidHeaderName`] if a custom header name is empty or
    ///   contains whitespace, a control character or `:`.
    /// - [`Error::InvalidHeaderValue`] if the subject or a custom header value
    ///   contains a line break.
    pub fn build(self) -> Result<Message, Error> {
        let addresses = std::iter::once(&self.from)
            .chain(&self.to)
            .chain(&self.cc)
            .chain(&self.bcc)
            .chain(&self.reply_to);
        for address in addresses {
            validate_address(address)?;
        }
        validate_value("Subject", &self.subject)?;
        for (name, value) in &self.headers {
            validate_name(name)?;
            validate_value(name, value)?;
        }

        Ok(Message {
            from: self.from,
            to: self.to,
            cc: self.cc,
            bcc: self.bcc,
            reply_to: self.reply_to,
            subject: self.subject,
            body: self.body,
            headers: self.headers,
        })
    }
}

fn has_line_break(s: &str) -> bool {
    s.contains(['\r', '\n'])
}

fn validate_address(address: &str) -> Result<(), Error> {
    let valid = match address.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty() && !domain.is_empty() && !domain.contains('@')
        }
        None => false,
    };
    if valid && !has_line_break(address) {
        Ok(())
    } else {
        Err(Error::InvalidAddress(address.to_owned()))
    }
}

fn validate_name(name: &str) -> Result<(), Error> {
    let valid = !name.is_empty()
        && !name
            .chars()
            .any(|c| c == ':' || c.is_whitespace() || c.is_control());
    if valid {
        Ok(())
    } else {
        Err(Error::InvalidHeaderName(name.to_owned()))
    }
}

fn validate_value(name: &str, value: &str) -> Result<(), Error> {
    if has_line_break(value) {
        Err(Error::InvalidHeaderValue(name.to_owned()))
    } else {
        Ok(())
    }
}

/// Why a [`Message`] could not be created.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// An address does not contain exactly one `@` with text on both sides,
    /// or contains a line break. Holds the offending address.
    InvalidAddress(String),
    /// A custom header name is empty or contains whitespace, a control
    /// character or `:`. Holds the offending name.
    InvalidHeaderName(String),
    /// The subject or a custom header value contains a line break, which would
    /// corrupt the rendered headers. Holds the name of the header.
    InvalidHeaderValue(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidAddress(a) => write!(f, "invalid email address: {a:?}"),
            Error::InvalidHeaderName(n) => write!(f, "invalid header name: {n:?}"),
            Error::InvalidHeaderValue(n) => {
                write!(f, "value of header {n:?} must not contain a line break")
            }
        }
    }
}

impl std::error::Error for Error {}
