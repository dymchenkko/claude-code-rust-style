//! The [`Message`] type and its builder.

use crate::Error;

/// A validated plain-text email message.
///
/// Every `Message` has a sender and at least one `To` recipient, and every
/// address in it is valid. Use [`Message::new`] for the simple case and
/// [`Message::builder`] to add optional parts.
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
    /// Creates a message from `from` to a single recipient `to`, with an
    /// empty subject and body and no optional parts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidAddress`] if either address is invalid.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Result<Self, Error> {
        Self::builder(from, to).build()
    }

    /// Starts composing a message from `from` to the recipient `to`.
    ///
    /// Addresses and headers are validated when [`MessageBuilder::build`] is
    /// called.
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
    pub fn to(&self) -> impl ExactSizeIterator<Item = &str> {
        self.to.iter().map(String::as_str)
    }

    /// Returns the `Cc` recipients, in the order they were added.
    pub fn cc(&self) -> impl ExactSizeIterator<Item = &str> {
        self.cc.iter().map(String::as_str)
    }

    /// Returns the `Bcc` recipients, in the order they were added.
    pub fn bcc(&self) -> impl ExactSizeIterator<Item = &str> {
        self.bcc.iter().map(String::as_str)
    }

    /// Returns the `Reply-To` address, if set.
    pub fn reply_to(&self) -> Option<&str> {
        self.reply_to.as_deref()
    }

    /// Returns the subject. Empty if none was set.
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Returns the plain-text body. Empty if none was set.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Returns the custom headers as `(name, value)` pairs, in the order they
    /// were added.
    pub fn headers(&self) -> impl ExactSizeIterator<Item = (&str, &str)> {
        self.headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// Renders the message as text.
    ///
    /// Headers come one per line in this order: `From`, `To`, `Cc` (only if
    /// there are `Cc` recipients), `Reply-To` (only if set), `Subject`, then
    /// the custom headers in the order they were added. An empty line follows,
    /// then the body. Lines end with `\n`. `Bcc` recipients are never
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

    fn validate(&self) -> Result<(), Error> {
        let addresses = std::iter::once(&self.from)
            .chain(&self.to)
            .chain(&self.cc)
            .chain(&self.bcc)
            .chain(&self.reply_to);
        for address in addresses {
            validate_address(address)?;
        }
        validate_header_value(&self.subject)?;
        for (name, value) in &self.headers {
            validate_header_name(name)?;
            validate_header_value(value)?;
        }
        Ok(())
    }
}

/// Composes a [`Message`] with optional parts.
///
/// Created by [`Message::builder`]. Nothing is validated until
/// [`build`](MessageBuilder::build) is called.
///
/// ```
/// use mailcompose::Message;
///
/// # fn main() -> Result<(), mailcompose::Error> {
/// let message = Message::builder("alice@example.com", "bob@example.com")
///     .to("dave@example.com")
///     .bcc("audit@example.com")
///     .reply_to("team@example.com")
///     .header("X-Priority", "1")
///     .build()?;
/// assert_eq!(message.to().count(), 2);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a MessageBuilder does nothing until `build` is called"]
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

    /// Adds a `Bcc` recipient. `Bcc` recipients are never rendered.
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
    /// added; adding the same name twice keeps both.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.message.headers.push((name.into(), value.into()));
        self
    }

    /// Validates the composed parts and returns the finished [`Message`].
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidAddress`] if any address does not contain exactly
    ///   one `@` with text on both sides, or contains a line break.
    /// - [`Error::InvalidHeaderName`] if a custom header name is empty or
    ///   contains anything other than printable ASCII excluding `:`.
    /// - [`Error::InvalidHeaderValue`] if the subject or a custom header
    ///   value contains a line break.
    pub fn build(self) -> Result<Message, Error> {
        self.message.validate()?;
        Ok(self.message)
    }
}

fn push_header(out: &mut String, name: &str, value: &str) {
    out.push_str(name);
    out.push_str(": ");
    out.push_str(value);
    out.push('\n');
}

fn has_line_break(s: &str) -> bool {
    s.contains(['\r', '\n'])
}

fn validate_address(address: &str) -> Result<(), Error> {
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
        Err(Error::InvalidAddress(address.to_owned()))
    }
}

fn validate_header_name(name: &str) -> Result<(), Error> {
    // RFC 5322 field names: printable US-ASCII except ':'.
    let valid = !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic() && b != b':');
    if valid {
        Ok(())
    } else {
        Err(Error::InvalidHeaderName(name.to_owned()))
    }
}

fn validate_header_value(value: &str) -> Result<(), Error> {
    if has_line_break(value) {
        Err(Error::InvalidHeaderValue(value.to_owned()))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_creates_minimal_message() {
        let message = Message::new("alice@example.com", "bob@example.com").unwrap();

        assert_eq!(message.from(), "alice@example.com");
        assert_eq!(message.to().collect::<Vec<_>>(), ["bob@example.com"]);
        assert_eq!(message.cc().len(), 0);
        assert_eq!(message.bcc().len(), 0);
        assert_eq!(message.reply_to(), None);
        assert_eq!(message.subject(), "");
        assert_eq!(message.body(), "");
        assert_eq!(message.headers().len(), 0);
        assert_eq!(
            message.render(),
            "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n"
        );
    }

    #[test]
    fn builder_composes_message_with_all_optional_parts() {
        let message = Message::builder("alice@example.com", "bob@example.com")
            .to("dave@example.com")
            .cc("carol@example.com")
            .cc("erin@example.com")
            .bcc("audit@example.com")
            .reply_to("team@example.com")
            .subject("Quarterly report")
            .body("Attached.\nThanks!")
            .header("X-Priority", "1")
            .header("X-Mailer", "mailcompose")
            .build()
            .unwrap();

        assert_eq!(
            message.render(),
            "From: alice@example.com\n\
             To: bob@example.com, dave@example.com\n\
             Cc: carol@example.com, erin@example.com\n\
             Reply-To: team@example.com\n\
             Subject: Quarterly report\n\
             X-Priority: 1\n\
             X-Mailer: mailcompose\n\
             \n\
             Attached.\nThanks!"
        );
        assert_eq!(message.bcc().collect::<Vec<_>>(), ["audit@example.com"]);
    }

    #[test]
    fn builder_composes_message_with_some_optional_parts() {
        let message = Message::builder("alice@example.com", "bob@example.com")
            .reply_to("noreply@example.com")
            .header("X-Tag", "a")
            .body("Hi")
            .build()
            .unwrap();

        assert_eq!(
            message.render(),
            "From: alice@example.com\n\
             To: bob@example.com\n\
             Reply-To: noreply@example.com\n\
             Subject: \n\
             X-Tag: a\n\
             \n\
             Hi"
        );
    }

    #[test]
    fn render_omits_bcc() {
        let message = Message::builder("alice@example.com", "bob@example.com")
            .bcc("secret@example.com")
            .build()
            .unwrap();

        assert!(!message.render().contains("secret@example.com"));
        assert!(!message.render().contains("Bcc"));
    }

    #[test]
    fn custom_headers_keep_insertion_order_and_duplicates() {
        let message = Message::builder("alice@example.com", "bob@example.com")
            .header("X-B", "2")
            .header("X-A", "1")
            .header("X-B", "3")
            .build()
            .unwrap();

        assert_eq!(
            message.headers().collect::<Vec<_>>(),
            [("X-B", "2"), ("X-A", "1"), ("X-B", "3")]
        );
    }

    #[test]
    fn later_subject_and_reply_to_replace_earlier_ones() {
        let message = Message::builder("alice@example.com", "bob@example.com")
            .subject("first")
            .subject("second")
            .reply_to("one@example.com")
            .reply_to("two@example.com")
            .build()
            .unwrap();

        assert_eq!(message.subject(), "second");
        assert_eq!(message.reply_to(), Some("two@example.com"));
    }

    #[test]
    fn rejects_invalid_addresses() {
        for bad in [
            "",
            "alice",
            "@example.com",
            "alice@",
            "a@b@c",
            "@",
            "a@b\nX: y",
        ] {
            assert_eq!(
                Message::new(bad, "bob@example.com"),
                Err(Error::InvalidAddress(bad.to_owned())),
                "address {bad:?}"
            );
        }
    }

    #[test]
    fn rejects_invalid_address_in_any_position() {
        let bad = "not-an-address";
        let builders = [
            Message::builder(bad, "bob@example.com"),
            Message::builder("alice@example.com", bad),
            Message::builder("alice@example.com", "bob@example.com").to(bad),
            Message::builder("alice@example.com", "bob@example.com").cc(bad),
            Message::builder("alice@example.com", "bob@example.com").bcc(bad),
            Message::builder("alice@example.com", "bob@example.com").reply_to(bad),
        ];
        for builder in builders {
            assert_eq!(builder.build(), Err(Error::InvalidAddress(bad.to_owned())));
        }
    }

    #[test]
    fn rejects_invalid_header_names() {
        for bad in ["", "X Bad", "X:Bad", "X-Bad\n"] {
            let result = Message::builder("alice@example.com", "bob@example.com")
                .header(bad, "v")
                .build();
            assert_eq!(
                result,
                Err(Error::InvalidHeaderName(bad.to_owned())),
                "name {bad:?}"
            );
        }
    }

    #[test]
    fn rejects_line_breaks_in_subject_and_header_values() {
        let injected = "hi\r\nBcc: evil@example.com";
        let subject_result = Message::builder("alice@example.com", "bob@example.com")
            .subject(injected)
            .build();
        let header_result = Message::builder("alice@example.com", "bob@example.com")
            .header("X-Note", injected)
            .build();

        assert_eq!(
            subject_result,
            Err(Error::InvalidHeaderValue(injected.to_owned()))
        );
        assert_eq!(
            header_result,
            Err(Error::InvalidHeaderValue(injected.to_owned()))
        );
    }
}
