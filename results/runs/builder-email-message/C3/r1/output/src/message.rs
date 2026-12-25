use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Write as _};

use crate::Address;

/// Header names managed by [`Message`] itself; custom headers may not reuse them.
///
/// Allowing e.g. a custom `Bcc` header would leak blind-copy recipients into
/// the rendered text, and a second `From` would make the message ambiguous.
const RESERVED_HEADERS: [&str; 6] = ["From", "To", "Cc", "Bcc", "Reply-To", "Subject"];

/// A plain-text email message.
///
/// A `Message` always has a sender and at least one `To` recipient, and every
/// part of it is valid. Use [`Message::new`] for the minimal case and
/// [`Message::builder`] to add optional parts.
///
/// # Examples
///
/// ```
/// use mailcompose::{Address, Message};
///
/// let msg = Message::builder(
///     Address::new("alice@example.com")?,
///     Address::new("bob@example.com")?,
/// )
/// .cc(Address::new("carol@example.com")?)
/// .subject("Lunch")
/// .body("Noon?")
/// .build()?;
///
/// assert_eq!(
///     msg.render(),
///     "From: alice@example.com\n\
///      To: bob@example.com\n\
///      Cc: carol@example.com\n\
///      Subject: Lunch\n\
///      \n\
///      Noon?",
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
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
    /// Creates a message from `from` to a single recipient `to`, with no optional parts.
    ///
    /// # Examples
    ///
    /// ```
    /// use mailcompose::{Address, Message};
    ///
    /// let msg = Message::new(
    ///     Address::new("alice@example.com")?,
    ///     Address::new("bob@example.com")?,
    /// );
    /// assert_eq!(msg.subject(), "");
    /// # Ok::<(), mailcompose::AddressError>(())
    /// ```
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
    #[must_use]
    pub fn builder(from: Address, to: Address) -> MessageBuilder {
        MessageBuilder {
            msg: Self::new(from, to),
        }
    }

    /// Returns the sender.
    #[must_use]
    pub fn from(&self) -> &Address {
        &self.from
    }

    /// Returns the `To` recipients; never empty.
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

    /// Returns the subject; empty if none was set.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Returns the body; empty if none was set.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Returns the custom headers as `(name, value)` pairs, in insertion order.
    #[must_use]
    pub fn headers(&self) -> impl ExactSizeIterator<Item = (&str, &str)> {
        self.headers.iter().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    /// Renders the message as text.
    ///
    /// Headers appear one per line in this order: `From`, `To`, `Cc` (only if
    /// any), `Reply-To` (only if set), `Subject`, then custom headers in
    /// insertion order. An empty line separates headers from the body. Lines
    /// end with `\n`. Multiple addresses are joined with `, `. `Bcc`
    /// recipients are never included.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::with_capacity(256 + self.body.len());
        // Writing to a `String` cannot fail.
        let _ = writeln!(out, "From: {}", self.from);
        push_list(&mut out, "To", &self.to);
        if !self.cc.is_empty() {
            push_list(&mut out, "Cc", &self.cc);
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
}

fn push_list(out: &mut String, name: &str, addrs: &[Address]) {
    out.push_str(name);
    out.push_str(": ");
    for (i, addr) in addrs.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(addr.as_str());
    }
    out.push('\n');
}

/// Builder for a [`Message`] with optional parts.
///
/// Created via [`Message::builder`]. Setters never fail; [`build`](Self::build)
/// validates the subject and custom headers.
#[derive(Debug, Clone)]
pub struct MessageBuilder {
    msg: Message,
}

impl MessageBuilder {
    /// Adds another `To` recipient.
    #[must_use]
    pub fn to(mut self, addr: Address) -> Self {
        self.msg.to.push(addr);
        self
    }

    /// Adds a `Cc` recipient.
    #[must_use]
    pub fn cc(mut self, addr: Address) -> Self {
        self.msg.cc.push(addr);
        self
    }

    /// Adds a `Bcc` recipient.
    #[must_use]
    pub fn bcc(mut self, addr: Address) -> Self {
        self.msg.bcc.push(addr);
        self
    }

    /// Sets the `Reply-To` address, replacing any previous one.
    #[must_use]
    pub fn reply_to(mut self, addr: Address) -> Self {
        self.msg.reply_to = Some(addr);
        self
    }

    /// Sets the subject, replacing any previous one.
    #[must_use]
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.msg.subject = subject.into();
        self
    }

    /// Sets the body, replacing any previous one.
    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.msg.body = body.into();
        self
    }

    /// Appends a custom header; headers render in the order they were added.
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.msg.headers.push((name.into(), value.into()));
        self
    }

    /// Validates the collected parts and returns the finished [`Message`].
    ///
    /// # Errors
    ///
    /// Returns a [`HeaderError`] if
    /// - the subject or a custom header value contains a line break (`\r` or `\n`),
    /// - a custom header name is empty, contains characters other than
    ///   printable ASCII, or contains `:`,
    /// - a custom header name matches (case-insensitively) a header the
    ///   message manages itself: `From`, `To`, `Cc`, `Bcc`, `Reply-To`, `Subject`.
    pub fn build(self) -> Result<Message, HeaderError> {
        if has_line_break(&self.msg.subject) {
            return Err(HeaderError::new("Subject", HeaderReason::LineBreak));
        }
        for (name, value) in &self.msg.headers {
            if name.is_empty() || !name.bytes().all(|b| b.is_ascii_graphic() && b != b':') {
                return Err(HeaderError::new(name, HeaderReason::InvalidName));
            }
            if RESERVED_HEADERS
                .iter()
                .any(|r| r.eq_ignore_ascii_case(name))
            {
                return Err(HeaderError::new(name, HeaderReason::Reserved));
            }
            if has_line_break(value) {
                return Err(HeaderError::new(name, HeaderReason::LineBreak));
            }
        }
        Ok(self.msg)
    }
}

fn has_line_break(s: &str) -> bool {
    s.contains(['\r', '\n'])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderReason {
    InvalidName,
    Reserved,
    LineBreak,
}

/// Error returned by [`MessageBuilder::build`] for an invalid subject or custom header.
#[derive(Debug)]
pub struct HeaderError {
    name: String,
    reason: HeaderReason,
    backtrace: Backtrace,
}

impl HeaderError {
    fn new(name: impl Into<String>, reason: HeaderReason) -> Self {
        Self {
            name: name.into(),
            reason,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the name of the offending header (`Subject` for the subject).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns `true` if the header name itself is malformed.
    #[must_use]
    pub fn is_invalid_name(&self) -> bool {
        self.reason == HeaderReason::InvalidName
    }

    /// Returns `true` if a custom header reused a name managed by [`Message`].
    #[must_use]
    pub fn is_reserved(&self) -> bool {
        self.reason == HeaderReason::Reserved
    }

    /// Returns `true` if the header value contained a line break.
    #[must_use]
    pub fn is_line_break(&self) -> bool {
        self.reason == HeaderReason::LineBreak
    }
}

impl fmt::Display for HeaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.reason {
            HeaderReason::InvalidName => "name must be non-empty printable ASCII without ':'",
            HeaderReason::Reserved => {
                "name is managed by the message and cannot be set as a custom header"
            }
            HeaderReason::LineBreak => "value must not contain line breaks",
        };
        write!(f, "invalid header {:?}: {what}", self.name)?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for HeaderError {}
