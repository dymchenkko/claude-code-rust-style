use std::fmt;

use crate::MessageError;

/// A plain email message with a sender and at least one `To` recipient.
///
/// A `Message` is always valid: every address contains exactly one `@` with text
/// on both sides, and the subject and custom headers each fit on a single line.
/// Invalid input is rejected by [`Message::new`] or [`MessageBuilder::build`].
///
/// # Examples
///
/// A message with just a sender and a recipient:
///
/// ```
/// use mailcompose::Message;
///
/// let message = Message::new("alice@example.com", "bob@example.com")?;
/// assert_eq!(
///     message.render(),
///     "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n",
/// );
/// # Ok::<(), mailcompose::MessageError>(())
/// ```
///
/// A message with several optional parts, composed with [`Message::builder`]:
///
/// ```
/// use mailcompose::Message;
///
/// let message = Message::builder("alice@example.com", "bob@example.com")
///     .to("carol@example.com")
///     .cc("dave@example.com")
///     .bcc("audit@example.com")
///     .reply_to("support@example.com")
///     .subject("Quarterly report")
///     .header("X-Priority", "1")
///     .body("Please find the report attached.\n")
///     .build()?;
///
/// assert_eq!(
///     message.render(),
///     "From: alice@example.com\n\
///      To: bob@example.com, carol@example.com\n\
///      Cc: dave@example.com\n\
///      Reply-To: support@example.com\n\
///      Subject: Quarterly report\n\
///      X-Priority: 1\n\
///      \n\
///      Please find the report attached.\n",
/// );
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
    /// Creates a message from `from` to a single recipient `to`, with an empty
    /// subject and body and no other optional parts.
    ///
    /// Use [`Message::builder`] to set optional parts.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`MessageError::is_invalid_address`] is `true`
    /// if `from` or `to` does not contain exactly one `@` with text on both sides,
    /// or contains a line break.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Result<Self, MessageError> {
        Self::builder(from, to).build()
    }

    /// Starts composing a message from `from` to the recipient `to`.
    ///
    /// Addresses and headers are validated when [`MessageBuilder::build`] is called.
    ///
    /// # Examples
    ///
    /// ```
    /// use mailcompose::Message;
    ///
    /// let message = Message::builder("alice@example.com", "bob@example.com")
    ///     .subject("Hello")
    ///     .body("Hi Bob!")
    ///     .build()?;
    /// assert_eq!(message.subject(), "Hello");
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

    /// Returns the `To` recipients, in the order they were added. Never empty.
    pub fn to(&self) -> impl ExactSizeIterator<Item = &str> {
        self.to.iter().map(String::as_str)
    }

    /// Returns the `Cc` recipients, in the order they were added.
    pub fn cc(&self) -> impl ExactSizeIterator<Item = &str> {
        self.cc.iter().map(String::as_str)
    }

    /// Returns the `Bcc` recipients, in the order they were added.
    ///
    /// These are never included in [`render`](Self::render).
    pub fn bcc(&self) -> impl ExactSizeIterator<Item = &str> {
        self.bcc.iter().map(String::as_str)
    }

    /// Returns the `Reply-To` address, if set.
    #[must_use]
    pub fn reply_to(&self) -> Option<&str> {
        self.reply_to.as_deref()
    }

    /// Returns the subject, which is empty unless set.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Returns the plain-text body, which is empty unless set.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Returns the custom headers as `(name, value)` pairs, in the order they were added.
    #[must_use]
    pub fn headers(&self) -> impl ExactSizeIterator<Item = (&str, &str)> {
        self.headers.iter().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    /// Renders the message as text.
    ///
    /// The output contains one header per line, in this order: `From`, `To`,
    /// `Cc` (only if there are `Cc` recipients), `Reply-To` (only if set),
    /// `Subject`, then the custom headers in the order they were added. An empty
    /// line follows, then the body. Lines end with `\n`. Multiple addresses are
    /// joined with `, `. `Bcc` recipients are never included.
    ///
    /// The [`Display`](fmt::Display) implementation produces the same text.
    #[must_use]
    pub fn render(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "From: {}", self.from)?;
        writeln!(f, "To: {}", self.to.join(", "))?;
        if !self.cc.is_empty() {
            writeln!(f, "Cc: {}", self.cc.join(", "))?;
        }
        if let Some(reply_to) = &self.reply_to {
            writeln!(f, "Reply-To: {reply_to}")?;
        }
        writeln!(f, "Subject: {}", self.subject)?;
        for (name, value) in &self.headers {
            writeln!(f, "{name}: {value}")?;
        }
        writeln!(f)?;
        f.write_str(&self.body)
    }
}

/// Builder for a [`Message`] with optional parts.
///
/// Created by [`Message::builder`]. Each method consumes and returns the builder,
/// so calls can be chained; finish with [`build`](Self::build).
#[derive(Debug, Clone)]
#[must_use = "a builder does nothing until `build` is called"]
pub struct MessageBuilder {
    message: Message,
}

impl MessageBuilder {
    /// Adds a `To` recipient after those already added.
    pub fn to(mut self, address: impl Into<String>) -> Self {
        self.message.to.push(address.into());
        self
    }

    /// Adds a `Cc` recipient after those already added.
    pub fn cc(mut self, address: impl Into<String>) -> Self {
        self.message.cc.push(address.into());
        self
    }

    /// Adds a `Bcc` recipient after those already added.
    ///
    /// `Bcc` recipients are never included in [`Message::render`].
    pub fn bcc(mut self, address: impl Into<String>) -> Self {
        self.message.bcc.push(address.into());
        self
    }

    /// Sets the `Reply-To` address, replacing any previously set.
    pub fn reply_to(mut self, address: impl Into<String>) -> Self {
        self.message.reply_to = Some(address.into());
        self
    }

    /// Sets the subject, replacing any previously set.
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.message.subject = subject.into();
        self
    }

    /// Sets the plain-text body, replacing any previously set.
    ///
    /// The body is rendered verbatim after the headers.
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.message.body = body.into();
        self
    }

    /// Adds a custom header after those already added.
    ///
    /// Headers are rendered as `name: value`, in the order they were added.
    /// Adding a header with the same name twice renders it twice.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.message.headers.push((name.into(), value.into()));
        self
    }

    /// Validates the parts and creates the [`Message`].
    ///
    /// # Errors
    ///
    /// Returns an error for which [`MessageError::is_invalid_address`] is `true`
    /// if any address does not contain exactly one `@` with text on both sides,
    /// or contains a line break.
    ///
    /// Returns an error for which [`MessageError::is_invalid_header`] is `true`
    /// if the subject or a header value contains a line break, or a header name
    /// is empty or contains anything other than printable ASCII excluding `:`.
    pub fn build(self) -> Result<Message, MessageError> {
        let m = &self.message;
        validate_address("From", &m.from)?;
        for address in &m.to {
            validate_address("To", address)?;
        }
        for address in &m.cc {
            validate_address("Cc", address)?;
        }
        for address in &m.bcc {
            validate_address("Bcc", address)?;
        }
        if let Some(address) = &m.reply_to {
            validate_address("Reply-To", address)?;
        }
        if has_line_break(&m.subject) {
            return Err(MessageError::invalid_header(
                "Subject",
                "value must not contain line breaks",
            ));
        }
        for (name, value) in &m.headers {
            validate_header(name, value)?;
        }
        Ok(self.message)
    }
}

fn validate_address(field: &'static str, address: &str) -> Result<(), MessageError> {
    let valid = match address.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && !domain.is_empty()
                && !domain.contains('@')
                && !has_line_break(address)
        }
        None => false,
    };
    if valid {
        Ok(())
    } else {
        Err(MessageError::invalid_address(field, address))
    }
}

fn validate_header(name: &str, value: &str) -> Result<(), MessageError> {
    // RFC 5322 field names: printable US-ASCII except ':'.
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| (b'!'..=b'~').contains(&b) && b != b':')
    {
        return Err(MessageError::invalid_header(
            name,
            "name must be non-empty printable ASCII without ':' or whitespace",
        ));
    }
    if has_line_break(value) {
        return Err(MessageError::invalid_header(
            name,
            "value must not contain line breaks",
        ));
    }
    Ok(())
}

fn has_line_break(s: &str) -> bool {
    s.contains(['\r', '\n'])
}
