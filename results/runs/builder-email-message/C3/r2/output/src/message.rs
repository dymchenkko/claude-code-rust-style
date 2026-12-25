use std::fmt::Write as _;

use crate::{Address, Error};

/// Header names managed by [`Message`] itself.
///
/// Custom headers with these names are rejected, since they would duplicate
/// or contradict the dedicated fields (and a custom `Bcc` header would reveal
/// blind-copy recipients).
const RESERVED_HEADERS: [&str; 6] = ["From", "To", "Cc", "Bcc", "Reply-To", "Subject"];

/// A plain email message with a sender and at least one `To` recipient.
///
/// Create a message with only the required parts via [`Message::new`], or use
/// [`Message::builder`] to add any combination of further recipients, a
/// `Reply-To` address, a subject, a body and custom headers.
///
/// A `Message` is always valid: all addresses are [`Address`] values, there
/// is at least one `To` recipient, and the subject and custom headers cannot
/// break the header layout.
///
/// # Examples
///
/// ```
/// use mailcompose::Message;
///
/// # fn main() -> Result<(), mailcompose::Error> {
/// let message = Message::builder("alice@example.com".parse()?, "bob@example.com".parse()?)
///     .reply_to("support@example.com".parse()?)
///     .subject("Hello")
///     .body("Hi Bob!")
///     .build()?;
///
/// assert_eq!(message.subject(), "Hello");
/// assert_eq!(message.to().len(), 1);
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
    /// no `Reply-To` address and no custom headers.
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
    /// See [`MessageBuilder`] for the optional parts that can be added.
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

    /// Returns the `Bcc` recipients.
    ///
    /// These are never included in [`render`](Self::render), but a mail
    /// transport needs them to deliver the message.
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

    /// Returns the plain-text body; empty if none was set.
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
    /// The output contains one header per line, in this order:
    ///
    /// 1. `From: <sender>`
    /// 2. `To: <recipients>`, joined with `, `
    /// 3. `Cc: <recipients>`, joined with `, ` (only if there are any)
    /// 4. `Reply-To: <address>` (only if set)
    /// 5. `Subject: <subject>` (always present, possibly empty)
    /// 6. each custom header as `Name: value`, in insertion order
    ///
    /// followed by an empty line and the body. Lines end with `\n`.
    /// `Bcc` recipients never appear in the output.
    ///
    /// # Examples
    ///
    /// ```
    /// use mailcompose::Message;
    ///
    /// # fn main() -> Result<(), mailcompose::Error> {
    /// let message = Message::builder("a@example.com".parse()?, "b@example.com".parse()?)
    ///     .to("c@example.com".parse()?)
    ///     .subject("Hi")
    ///     .body("Hello.")
    ///     .build()?;
    ///
    /// assert_eq!(
    ///     message.render(),
    ///     "From: a@example.com\nTo: b@example.com, c@example.com\nSubject: Hi\n\nHello.",
    /// );
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::new();
        push_header(&mut out, "From", self.from.as_str());
        push_address_list(&mut out, "To", &self.to);
        if !self.cc.is_empty() {
            push_address_list(&mut out, "Cc", &self.cc);
        }
        if let Some(reply_to) = &self.reply_to {
            push_header(&mut out, "Reply-To", reply_to.as_str());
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
    // Writing to a `String` cannot fail.
    let _ = writeln!(out, "{name}: {value}");
}

fn push_address_list(out: &mut String, name: &str, addresses: &[Address]) {
    out.push_str(name);
    out.push_str(": ");
    for (i, address) in addresses.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(address.as_str());
    }
    out.push('\n');
}

/// Builds a [`Message`] with any combination of optional parts.
///
/// Created via [`Message::builder`]. Methods that add recipients or headers
/// append on each call; methods that set a single value (`reply_to`,
/// `subject`, `body`) replace the previous value. Call
/// [`build`](Self::build) to validate and obtain the message.
///
/// # Examples
///
/// ```
/// use mailcompose::Message;
///
/// # fn main() -> Result<(), mailcompose::Error> {
/// let message = Message::builder("alice@example.com".parse()?, "bob@example.com".parse()?)
///     .to("dave@example.com".parse()?)
///     .cc("carol@example.com".parse()?)
///     .header("X-Mailer", "mailcompose")
///     .build()?;
///
/// assert_eq!(message.to().len(), 2);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a builder does nothing until `build` is called"]
pub struct MessageBuilder {
    message: Message,
}

impl MessageBuilder {
    /// Adds another `To` recipient.
    pub fn to(mut self, address: Address) -> Self {
        self.message.to.push(address);
        self
    }

    /// Adds a `Cc` recipient.
    pub fn cc(mut self, address: Address) -> Self {
        self.message.cc.push(address);
        self
    }

    /// Adds a `Bcc` recipient.
    pub fn bcc(mut self, address: Address) -> Self {
        self.message.bcc.push(address);
        self
    }

    /// Sets the `Reply-To` address.
    pub fn reply_to(mut self, address: Address) -> Self {
        self.message.reply_to = Some(address);
        self
    }

    /// Sets the subject.
    ///
    /// The subject must not contain line breaks; this is checked by
    /// [`build`](Self::build).
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.message.subject = subject.into();
        self
    }

    /// Sets the plain-text body.
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.message.body = body.into();
        self
    }

    /// Appends a custom header.
    ///
    /// Headers are rendered in the order they were added. Names and values
    /// are checked by [`build`](Self::build).
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.message.headers.push((name.into(), value.into()));
        self
    }

    /// Validates the parts and returns the finished [`Message`].
    ///
    /// # Errors
    ///
    /// Returns an error if
    ///
    /// - the subject contains a line break (`\r` or `\n`)
    ///   ([`Error::is_subject`]),
    /// - a custom header name is empty, contains characters other than
    ///   printable ASCII, contains `:`, or is one of `From`, `To`, `Cc`,
    ///   `Bcc`, `Reply-To` or `Subject` in any letter case
    ///   ([`Error::is_header`]),
    /// - a custom header value contains a line break ([`Error::is_header`]).
    pub fn build(self) -> Result<Message, Error> {
        let message = self.message;
        if has_line_break(&message.subject) {
            return Err(Error::subject());
        }
        for (name, value) in &message.headers {
            if let Err(reason) = validate_header_name(name) {
                return Err(Error::header_name(name.clone(), reason));
            }
            if has_line_break(value) {
                return Err(Error::header_value(name.clone()));
            }
        }
        Ok(message)
    }
}

fn has_line_break(s: &str) -> bool {
    s.contains(['\r', '\n'])
}

/// Checks a header name against RFC 5322 (`ftext`) and the reserved names.
fn validate_header_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("empty");
    }
    if !name.bytes().all(|b| b.is_ascii_graphic() && b != b':') {
        return Err("must be printable ASCII without spaces or ':'");
    }
    if RESERVED_HEADERS
        .iter()
        .any(|r| r.eq_ignore_ascii_case(name))
    {
        return Err("reserved; use the dedicated builder method instead");
    }
    Ok(())
}
