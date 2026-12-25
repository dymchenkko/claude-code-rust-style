//! The [`Message`] type and its builder.

use std::fmt::{self, Write as _};

use crate::address::Address;
use crate::error::MessageError;

/// A plain email message that is ready to be rendered.
///
/// A message always has a sender and at least one `To` recipient, and every
/// address in it is valid. Create one with [`Message::new`] or, if you need
/// any of the optional parts, with [`Message::builder`].
///
/// # Examples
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
    /// Creates a message from `from` to a single recipient `to`, with no
    /// subject, no body and nothing else.
    ///
    /// # Errors
    ///
    /// Returns a [`MessageError`] if either address is invalid. See
    /// [`Address`] for the rules.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Result<Self, MessageError> {
        Self::builder(from, to).build()
    }

    /// Starts building a message from `from` to the recipient `to`.
    ///
    /// Add optional parts with the [`MessageBuilder`] methods, then call
    /// [`MessageBuilder::build`]. Addresses are checked in `build`.
    ///
    /// # Examples
    ///
    /// ```
    /// use mailcompose::Message;
    ///
    /// let message = Message::builder("alice@example.com", "bob@example.com")
    ///     .to("dave@example.com")
    ///     .bcc("audit@example.com")
    ///     .reply_to("team@example.com")
    ///     .subject("Release notes")
    ///     .header("X-Priority", "1")
    ///     .body("See attached.")
    ///     .build()?;
    ///
    /// assert_eq!(message.to().len(), 2);
    /// # Ok::<(), mailcompose::MessageError>(())
    /// ```
    #[must_use]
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

    /// Returns the sender.
    #[must_use]
    pub fn from(&self) -> &Address {
        &self.from
    }

    /// Returns the `To` recipients, in the order they were added. Never empty.
    #[must_use]
    pub fn to(&self) -> &[Address] {
        &self.to
    }

    /// Returns the `Cc` recipients, in the order they were added.
    #[must_use]
    pub fn cc(&self) -> &[Address] {
        &self.cc
    }

    /// Returns the `Bcc` recipients, in the order they were added.
    ///
    /// These are not part of [`render`](Self::render)'s output; a mail
    /// transport needs them to know where else to deliver the message.
    #[must_use]
    pub fn bcc(&self) -> &[Address] {
        &self.bcc
    }

    /// Returns the `Reply-To` address, if one was set.
    #[must_use]
    pub fn reply_to(&self) -> Option<&Address> {
        self.reply_to.as_ref()
    }

    /// Returns the subject. Empty if none was set.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Returns the body. Empty if none was set.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Returns the custom headers as `(name, value)` pairs, in the order they
    /// were added.
    #[must_use]
    pub fn headers(&self) -> impl ExactSizeIterator<Item = (&str, &str)> {
        self.headers.iter().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    /// Renders the message as text.
    ///
    /// The output contains one header per line, in this order: `From`, `To`
    /// (addresses joined with `", "`), `Cc` (only if there are any),
    /// `Reply-To` (only if set), `Subject`, then the custom headers in the
    /// order they were added. An empty line follows, then the body. Every
    /// line ends with `\n`; the body is written as-is.
    ///
    /// `Bcc` recipients never appear in the output.
    ///
    /// This is the same text that the [`Display`](fmt::Display)
    /// implementation writes.
    #[must_use]
    pub fn render(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "From: {}", self.from)?;
        write_address_line(f, "To", &self.to)?;
        if !self.cc.is_empty() {
            write_address_line(f, "Cc", &self.cc)?;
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

fn write_address_line(
    f: &mut fmt::Formatter<'_>,
    name: &str,
    addresses: &[Address],
) -> fmt::Result {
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
/// Created by [`Message::builder`]. Each method adds or sets one part and
/// returns the builder, so calls can be chained. Nothing is checked until
/// [`build`](Self::build).
#[derive(Debug, Clone)]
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
    #[must_use]
    pub fn to(mut self, address: impl Into<String>) -> Self {
        self.to.push(address.into());
        self
    }

    /// Adds a `Cc` recipient.
    #[must_use]
    pub fn cc(mut self, address: impl Into<String>) -> Self {
        self.cc.push(address.into());
        self
    }

    /// Adds a `Bcc` recipient. `Bcc` recipients are never rendered.
    #[must_use]
    pub fn bcc(mut self, address: impl Into<String>) -> Self {
        self.bcc.push(address.into());
        self
    }

    /// Sets the `Reply-To` address, replacing any earlier one.
    #[must_use]
    pub fn reply_to(mut self, address: impl Into<String>) -> Self {
        self.reply_to = Some(address.into());
        self
    }

    /// Sets the subject, replacing any earlier one.
    #[must_use]
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = subject.into();
        self
    }

    /// Sets the plain-text body, replacing any earlier one.
    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = body.into();
        self
    }

    /// Adds a custom header. Headers are rendered in the order they are
    /// added, after `Subject`. Adding the same name twice keeps both.
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Checks every part and creates the [`Message`].
    ///
    /// # Errors
    ///
    /// Returns a [`MessageError`] if:
    ///
    /// - any address is invalid (see [`Address`]),
    /// - the subject contains a line break (`\r` or `\n`),
    /// - a header name is empty, or contains anything other than printable
    ///   ASCII characters excluding `:` and space,
    /// - a header value contains a line break.
    ///
    /// Line breaks are rejected because they would inject extra header lines
    /// into the rendered message.
    pub fn build(self) -> Result<Message, MessageError> {
        let from = parse("From", self.from)?;
        let to = parse_all("To", self.to)?;
        let cc = parse_all("Cc", self.cc)?;
        let bcc = parse_all("Bcc", self.bcc)?;
        let reply_to = self.reply_to.map(|a| parse("Reply-To", a)).transpose()?;

        if has_line_break(&self.subject) {
            return Err(MessageError::subject());
        }
        for (name, value) in &self.headers {
            if !is_valid_header_name(name) {
                return Err(MessageError::header_name(name.clone()));
            }
            if has_line_break(value) {
                return Err(MessageError::header_value(name.clone()));
            }
        }

        Ok(Message {
            from,
            to,
            cc,
            bcc,
            reply_to,
            subject: self.subject,
            body: self.body,
            headers: self.headers,
        })
    }
}

fn parse(field: &'static str, address: String) -> Result<Address, MessageError> {
    Address::new(address).map_err(|e| MessageError::address(field, e))
}

fn parse_all(field: &'static str, addresses: Vec<String>) -> Result<Vec<Address>, MessageError> {
    addresses.into_iter().map(|a| parse(field, a)).collect()
}

fn has_line_break(s: &str) -> bool {
    s.contains(['\r', '\n'])
}

/// RFC 5322 field names: printable US-ASCII (33..=126) except `:`.
fn is_valid_header_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| (33..=126).contains(&b) && b != b':')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error as _;

    #[test]
    fn new_has_nothing_optional() {
        let m = Message::new("a@x", "b@y").unwrap();
        assert_eq!(m.from().as_str(), "a@x");
        assert_eq!(m.to().len(), 1);
        assert!(m.cc().is_empty() && m.bcc().is_empty());
        assert!(m.reply_to().is_none());
        assert_eq!(m.subject(), "");
        assert_eq!(m.body(), "");
        assert_eq!(m.headers().len(), 0);
        assert_eq!(m.render(), "From: a@x\nTo: b@y\nSubject: \n\n");
    }

    #[test]
    fn new_rejects_invalid_addresses() {
        assert!(
            Message::new("nope", "b@y")
                .unwrap_err()
                .is_invalid_address()
        );
        assert!(
            Message::new("a@x", "b@y@z")
                .unwrap_err()
                .is_invalid_address()
        );
    }

    #[test]
    fn every_address_field_is_validated() {
        let base = || Message::builder("a@x", "b@y");
        let cases = [
            ("To", base().to("bad")),
            ("Cc", base().cc("bad")),
            ("Bcc", base().bcc("bad@")),
            ("Reply-To", base().reply_to("@bad")),
        ];
        for (field, builder) in cases {
            let err = builder.build().unwrap_err();
            assert!(err.is_invalid_address(), "{field}");
            assert!(err.to_string().contains(field), "{err}");
            assert!(err.source().is_some());
        }
    }

    #[test]
    fn rejects_header_injection() {
        let base = || Message::builder("a@x", "b@y");
        assert!(
            base()
                .subject("hi\nBcc: x@y")
                .build()
                .unwrap_err()
                .is_invalid_subject()
        );
        assert!(
            base()
                .header("X-A", "1\r\nX-B: 2")
                .build()
                .unwrap_err()
                .is_invalid_header()
        );
        for bad in ["", "X A", "X:A", "X\nA", "Ünï"] {
            let err = base().header(bad, "v").build().unwrap_err();
            assert!(err.is_invalid_header(), "{bad:?}");
        }
    }

    #[test]
    fn body_may_contain_line_breaks() {
        let m = Message::builder("a@x", "b@y")
            .body("line 1\nline 2\n")
            .build()
            .unwrap();
        assert!(m.render().ends_with("\n\nline 1\nline 2\n"));
    }

    #[test]
    fn later_reply_to_subject_body_replace_earlier() {
        let m = Message::builder("a@x", "b@y")
            .reply_to("r1@x")
            .reply_to("r2@x")
            .subject("one")
            .subject("two")
            .body("one")
            .body("two")
            .build()
            .unwrap();
        assert_eq!(m.reply_to().unwrap().as_str(), "r2@x");
        assert_eq!(m.subject(), "two");
        assert_eq!(m.body(), "two");
    }
}
