use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter, Write as _};

use crate::Address;

/// Header names managed by [`Message`] itself.
///
/// Custom headers with these names are rejected (case-insensitively), since
/// they would duplicate or contradict the message's own fields. `Bcc` is in
/// the list so a custom header cannot disclose blind recipients.
const RESERVED_HEADERS: [&str; 6] = ["From", "To", "Cc", "Bcc", "Reply-To", "Subject"];

/// A plain-text email message.
///
/// A message always has a sender and at least one `To` recipient. It may
/// also have `Cc` and `Bcc` recipients, a `Reply-To` address, a subject, a
/// body and custom headers. Every `Message` is valid: its addresses were
/// checked by [`Address`], and its subject and headers by
/// [`MessageBuilder::build`].
///
/// # Examples
///
/// ```
/// use mailcompose::{Address, Message};
///
/// # fn main() -> Result<(), mailcompose::AddressError> {
/// let message = Message::new(
///     Address::parse("alice@example.com")?,
///     Address::parse("bob@example.com")?,
/// );
///
/// assert_eq!(
///     message.render(),
///     "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n",
/// );
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    from: Address,
    to: Vec<Address>,
    cc: Vec<Address>,
    bcc: Vec<Address>,
    reply_to: Option<Address>,
    subject: String,
    body: String,
    headers: Vec<(String, String)>,
}

impl Message {
    /// Creates a message from `from` to a single recipient `to`.
    ///
    /// The subject and body are empty, and there are no other recipients,
    /// `Reply-To` address or custom headers. Use [`Message::builder`] to set
    /// any of those.
    #[must_use]
    pub fn new(from: Address, to: Address) -> Self {
        Self {
            from,
            to: vec![to],
            cc: Vec::new(),
            bcc: Vec::new(),
            reply_to: None,
            subject: String::new(),
            body: String::new(),
            headers: Vec::new(),
        }
    }

    /// Starts building a message from `from` to the first recipient `to`.
    ///
    /// # Examples
    ///
    /// ```
    /// use mailcompose::Message;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let message = Message::builder("alice@example.com".parse()?, "bob@example.com".parse()?)
    ///     .to("dave@example.com".parse()?)
    ///     .bcc("audit@example.com".parse()?)
    ///     .subject("Report")
    ///     .build()?;
    ///
    /// assert_eq!(message.to().len(), 2);
    /// assert!(!message.render().contains("audit@example.com"));
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn builder(from: Address, to: Address) -> MessageBuilder {
        MessageBuilder {
            message: Self::new(from, to),
        }
    }

    /// Returns the sender.
    #[must_use]
    pub fn from(&self) -> &Address {
        &self.from
    }

    /// Returns the `To` recipients; there is always at least one.
    #[must_use]
    pub fn to(&self) -> &[Address] {
        &self.to
    }

    /// Returns the `Cc` recipients.
    #[must_use]
    pub fn cc(&self) -> &[Address] {
        &self.cc
    }

    /// Returns the `Bcc` recipients, which are never rendered.
    #[must_use]
    pub fn bcc(&self) -> &[Address] {
        &self.bcc
    }

    /// Returns the `Reply-To` address, if set.
    #[must_use]
    pub fn reply_to(&self) -> Option<&Address> {
        self.reply_to.as_ref()
    }

    /// Returns the subject, which is empty unless set.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Returns the body, which is empty unless set.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Returns the custom headers as `(name, value)` pairs in insertion order.
    #[must_use]
    pub fn headers(&self) -> impl ExactSizeIterator<Item = (&str, &str)> + DoubleEndedIterator {
        self.headers.iter().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    /// Renders the message as text.
    ///
    /// See the [crate documentation](crate#rendered-format) for the exact
    /// format. The same text is produced by the [`Display`] implementation.
    #[must_use]
    pub fn render(&self) -> String {
        self.to_string()
    }
}

impl Display for Message {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "From: {}", self.from)?;
        write_list(f, "To", &self.to)?;
        if !self.cc.is_empty() {
            write_list(f, "Cc", &self.cc)?;
        }
        if let Some(reply_to) = &self.reply_to {
            writeln!(f, "Reply-To: {reply_to}")?;
        }
        writeln!(f, "Subject: {}", self.subject)?;
        for (name, value) in &self.headers {
            writeln!(f, "{name}: {value}")?;
        }
        f.write_char('\n')?;
        f.write_str(&self.body)
    }
}

fn write_list(f: &mut Formatter<'_>, name: &str, addresses: &[Address]) -> fmt::Result {
    write!(f, "{name}: ")?;
    for (i, address) in addresses.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        f.write_str(address.as_str())?;
    }
    f.write_char('\n')
}

/// Builds a [`Message`] with optional parts.
///
/// Created by [`Message::builder`]. Setters never fail; the subject and
/// custom headers are checked once, in [`MessageBuilder::build`].
#[derive(Debug, Clone)]
pub struct MessageBuilder {
    message: Message,
}

impl MessageBuilder {
    /// Adds another `To` recipient.
    #[must_use]
    pub fn to(mut self, address: Address) -> Self {
        self.message.to.push(address);
        self
    }

    /// Adds a `Cc` recipient.
    #[must_use]
    pub fn cc(mut self, address: Address) -> Self {
        self.message.cc.push(address);
        self
    }

    /// Adds a `Bcc` recipient, which is never rendered.
    #[must_use]
    pub fn bcc(mut self, address: Address) -> Self {
        self.message.bcc.push(address);
        self
    }

    /// Sets the `Reply-To` address, replacing any earlier one.
    #[must_use]
    pub fn reply_to(mut self, address: Address) -> Self {
        self.message.reply_to = Some(address);
        self
    }

    /// Sets the subject, replacing any earlier one.
    #[must_use]
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.message.subject = subject.into();
        self
    }

    /// Sets the body, replacing any earlier one.
    ///
    /// The body is rendered exactly as given, so it may contain any text,
    /// including line breaks.
    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.message.body = body.into();
        self
    }

    /// Appends a custom header; headers render in the order they were added.
    ///
    /// Adding the same name twice keeps both headers.
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.message.headers.push((name.into(), value.into()));
        self
    }

    /// Finishes the message.
    ///
    /// # Errors
    ///
    /// Returns a [`HeaderError`] if
    ///
    /// - the subject contains a line break (`\r` or `\n`),
    /// - a custom header name is empty, or contains a character other than
    ///   printable, non-space ASCII, or contains `:`,
    /// - a custom header name is one the message manages itself (`From`,
    ///   `To`, `Cc`, `Bcc`, `Reply-To` or `Subject`, in any letter case),
    /// - a custom header value contains a line break.
    pub fn build(self) -> Result<Message, HeaderError> {
        let message = self.message;
        if has_line_break(&message.subject) {
            return Err(HeaderError::new(HeaderErrorKind::LineBreak, "Subject"));
        }
        for (name, value) in &message.headers {
            if !is_valid_name(name) {
                return Err(HeaderError::new(HeaderErrorKind::InvalidName, name));
            }
            if RESERVED_HEADERS
                .iter()
                .any(|r| r.eq_ignore_ascii_case(name))
            {
                return Err(HeaderError::new(HeaderErrorKind::Reserved, name));
            }
            if has_line_break(value) {
                return Err(HeaderError::new(HeaderErrorKind::LineBreak, name));
            }
        }
        Ok(message)
    }
}

fn has_line_break(s: &str) -> bool {
    s.contains(['\r', '\n'])
}

/// Checks a header field name per RFC 5322, section 3.6.8.
fn is_valid_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic() && b != b':')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderErrorKind {
    InvalidName,
    Reserved,
    LineBreak,
}

/// The error returned when a message's subject or a custom header is invalid.
///
/// See [`MessageBuilder::build`] for the conditions that cause it.
#[derive(Debug)]
pub struct HeaderError {
    kind: HeaderErrorKind,
    name: String,
    backtrace: Backtrace,
}

impl HeaderError {
    fn new(kind: HeaderErrorKind, name: &str) -> Self {
        Self {
            kind,
            name: name.to_owned(),
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the name of the offending header, `Subject` for the subject.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns `true` if the header name itself is malformed.
    #[must_use]
    pub fn is_invalid_name(&self) -> bool {
        self.kind == HeaderErrorKind::InvalidName
    }

    /// Returns `true` if the header name is one the message manages itself.
    #[must_use]
    pub fn is_reserved(&self) -> bool {
        self.kind == HeaderErrorKind::Reserved
    }

    /// Returns `true` if the header value or subject contains a line break.
    #[must_use]
    pub fn is_line_break(&self) -> bool {
        self.kind == HeaderErrorKind::LineBreak
    }
}

impl Display for HeaderError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let name = self.name.escape_debug();
        match self.kind {
            HeaderErrorKind::InvalidName => write!(f, "invalid header name \"{name}\""),
            HeaderErrorKind::Reserved => {
                write!(
                    f,
                    "header \"{name}\" is managed by the message and cannot be added"
                )
            }
            HeaderErrorKind::LineBreak => write!(f, "header \"{name}\" contains a line break"),
        }?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for HeaderError {}
