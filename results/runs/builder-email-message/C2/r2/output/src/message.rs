use std::fmt::Write as _;

use crate::error::{ErrorKind, MessageError};

/// Header names managed by [`Message`] itself; these cannot be added as custom headers.
const RESERVED_HEADERS: [&str; 6] = ["From", "To", "Cc", "Bcc", "Reply-To", "Subject"];

/// A validated plain-text email message.
///
/// A `Message` always has a sender and at least one `To` recipient, and every
/// address and header in it is valid. Create one with [`Message::new`] or,
/// to set optional parts, with [`Message::builder`].
///
/// # Examples
///
/// ```
/// use mailcompose::Message;
///
/// let msg = Message::builder("alice@example.com", "bob@example.com")
///     .cc("carol@example.com")
///     .subject("Lunch?")
///     .body("Noon at the usual place.")
///     .build()?;
///
/// assert_eq!(msg.subject(), "Lunch?");
/// assert_eq!(msg.cc().collect::<Vec<_>>(), ["carol@example.com"]);
/// # Ok::<(), mailcompose::MessageError>(())
/// ```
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
    /// Creates a message from `from` to a single recipient `to`, with no optional parts.
    ///
    /// # Errors
    ///
    /// Returns an error if `from` or `to` is not a valid address; see
    /// [`MessageError::is_invalid_address`].
    ///
    /// # Examples
    ///
    /// ```
    /// use mailcompose::Message;
    ///
    /// let msg = Message::new("alice@example.com", "bob@example.com")?;
    /// assert_eq!(msg.from(), "alice@example.com");
    ///
    /// assert!(Message::new("alice@example.com", "not-an-address").is_err());
    /// # Ok::<(), mailcompose::MessageError>(())
    /// ```
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Result<Self, MessageError> {
        Self::builder(from, to).build()
    }

    /// Starts building a message from `from` to the first `To` recipient `to`.
    ///
    /// Nothing is validated until [`MessageBuilder::build`] is called.
    ///
    /// # Examples
    ///
    /// ```
    /// use mailcompose::Message;
    ///
    /// let msg = Message::builder("alice@example.com", "bob@example.com")
    ///     .subject("Hello")
    ///     .build()?;
    /// assert_eq!(msg.subject(), "Hello");
    /// # Ok::<(), mailcompose::MessageError>(())
    /// ```
    pub fn builder(from: impl Into<String>, to: impl Into<String>) -> MessageBuilder {
        MessageBuilder {
            message: Self {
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

    /// Returns the `To` recipients in the order they were added; never empty.
    #[must_use]
    pub fn to(&self) -> impl ExactSizeIterator<Item = &str> {
        self.to.iter().map(String::as_str)
    }

    /// Returns the `Cc` recipients in the order they were added.
    #[must_use]
    pub fn cc(&self) -> impl ExactSizeIterator<Item = &str> {
        self.cc.iter().map(String::as_str)
    }

    /// Returns the `Bcc` recipients in the order they were added.
    ///
    /// These are never included in [`render`](Self::render) output.
    #[must_use]
    pub fn bcc(&self) -> impl ExactSizeIterator<Item = &str> {
        self.bcc.iter().map(String::as_str)
    }

    /// Returns the `Reply-To` address, if set.
    #[must_use]
    pub fn reply_to(&self) -> Option<&str> {
        self.reply_to.as_deref()
    }

    /// Returns the subject; empty if none was set.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Returns the plain-text body; empty if none was set.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Returns the custom headers as `(name, value)` pairs in the order they were added.
    #[must_use]
    pub fn headers(&self) -> impl ExactSizeIterator<Item = (&str, &str)> {
        self.headers.iter().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    /// Renders the message as text.
    ///
    /// The output contains one header per line in this order: `From`, `To`,
    /// `Cc` (only if there are `Cc` recipients), `Reply-To` (only if set),
    /// `Subject`, then the custom headers in the order they were added. An empty
    /// line and the body follow. Lines end with `\n`. Multiple addresses are
    /// joined with `", "`. `Bcc` recipients are never included.
    ///
    /// # Examples
    ///
    /// ```
    /// use mailcompose::Message;
    ///
    /// let msg = Message::builder("alice@example.com", "bob@example.com")
    ///     .bcc("hidden@example.com")
    ///     .subject("Hi")
    ///     .body("Hello, Bob!")
    ///     .build()?;
    ///
    /// assert_eq!(
    ///     msg.render(),
    ///     "From: alice@example.com\nTo: bob@example.com\nSubject: Hi\n\nHello, Bob!",
    /// );
    /// # Ok::<(), mailcompose::MessageError>(())
    /// ```
    #[must_use]
    pub fn render(&self) -> String {
        // Writing to a `String` cannot fail, so the `fmt::Result`s are ignored.
        let mut out = String::new();
        let _ = writeln!(out, "From: {}", self.from);
        let _ = writeln!(out, "To: {}", self.to.join(", "));
        if !self.cc.is_empty() {
            let _ = writeln!(out, "Cc: {}", self.cc.join(", "));
        }
        if let Some(reply_to) = &self.reply_to {
            let _ = writeln!(out, "Reply-To: {reply_to}");
        }
        let _ = writeln!(out, "Subject: {}", self.subject);
        for (name, value) in &self.headers {
            let _ = writeln!(out, "{name}: {value}");
        }
        out.push('\n');
        out.push_str(&self.body);
        out
    }

    fn validate(&self) -> Result<(), MessageError> {
        validate_address("From", &self.from)?;
        for addr in &self.to {
            validate_address("To", addr)?;
        }
        for addr in &self.cc {
            validate_address("Cc", addr)?;
        }
        for addr in &self.bcc {
            validate_address("Bcc", addr)?;
        }
        if let Some(addr) = &self.reply_to {
            validate_address("Reply-To", addr)?;
        }
        validate_header_value("Subject", &self.subject)?;
        for (name, value) in &self.headers {
            validate_header_name(name)?;
            validate_header_value(name, value)?;
        }
        Ok(())
    }
}

/// Builder for a [`Message`] with optional parts.
///
/// Create one with [`Message::builder`], chain the setters you need, and
/// finish with [`build`](Self::build), which validates the message.
///
/// # Examples
///
/// ```
/// use mailcompose::Message;
///
/// let mut builder = Message::builder("alice@example.com", "bob@example.com");
/// for extra in ["carol@example.com", "dave@example.com"] {
///     builder = builder.cc(extra);
/// }
/// let msg = builder.subject("Team update").build()?;
/// assert_eq!(msg.cc().len(), 2);
/// # Ok::<(), mailcompose::MessageError>(())
/// ```
#[derive(Debug, Clone)]
#[must_use = "a builder does nothing until `build` is called"]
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

    /// Adds a `Bcc` recipient; these never appear in rendered output.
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

    /// Appends a custom header; headers render in the order they were added.
    ///
    /// Adding the same name more than once produces multiple header lines.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.message.headers.push((name.into(), value.into()));
        self
    }

    /// Validates and returns the finished message.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    ///
    /// - any address does not contain exactly one `@` with text on both sides,
    ///   or contains control characters
    ///   ([`MessageError::is_invalid_address`]);
    /// - a custom header name is empty, contains characters other than printable
    ///   ASCII excluding `:` and space, or is one of `From`, `To`, `Cc`, `Bcc`,
    ///   `Reply-To`, `Subject` (case-insensitive)
    ///   ([`MessageError::is_invalid_header_name`]);
    /// - the subject or a custom header value contains `\r` or `\n`
    ///   ([`MessageError::is_invalid_header_value`]).
    ///
    /// # Examples
    ///
    /// ```
    /// use mailcompose::Message;
    ///
    /// let err = Message::builder("alice@example.com", "bob@example.com")
    ///     .cc("carol@@example.com")
    ///     .build()
    ///     .unwrap_err();
    /// assert!(err.is_invalid_address());
    /// assert_eq!(err.field(), "Cc");
    /// ```
    pub fn build(self) -> Result<Message, MessageError> {
        self.message.validate()?;
        Ok(self.message)
    }
}

fn validate_address(field: &str, addr: &str) -> Result<(), MessageError> {
    let valid = match addr.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && !domain.is_empty()
                && !domain.contains('@')
                && !addr.chars().any(char::is_control)
        }
        None => false,
    };
    if valid {
        Ok(())
    } else {
        Err(MessageError::new(ErrorKind::Address, field, addr))
    }
}

fn validate_header_name(name: &str) -> Result<(), MessageError> {
    let well_formed = !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic() && b != b':');
    let reserved = RESERVED_HEADERS
        .iter()
        .any(|r| r.eq_ignore_ascii_case(name));
    if well_formed && !reserved {
        Ok(())
    } else {
        Err(MessageError::new(ErrorKind::HeaderName, name, name))
    }
}

fn validate_header_value(field: &str, value: &str) -> Result<(), MessageError> {
    if value.contains(['\r', '\n']) {
        Err(MessageError::new(ErrorKind::HeaderValue, field, value))
    } else {
        Ok(())
    }
}
