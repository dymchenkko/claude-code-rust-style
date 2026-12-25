//! Compose plain email messages.
//!
//! Reference solution following Microsoft's Pragmatic Rust Guidelines (M-INIT-BUILDER).

use std::backtrace::Backtrace;
use std::fmt;
use std::fmt::Write as _;

/// An address failed validation.
#[derive(Debug)]
pub struct InvalidAddressError {
    address: String,
    backtrace: Backtrace,
}

impl InvalidAddressError {
    /// The rejected address.
    pub fn address(&self) -> &str {
        &self.address
    }
}

impl fmt::Display for InvalidAddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "invalid email address {:?}", self.address)?;
        write!(f, "{}", self.backtrace)
    }
}

impl std::error::Error for InvalidAddressError {}

fn check(address: &str) -> Result<(), InvalidAddressError> {
    match address.split_once('@') {
        Some((user, host)) if !user.is_empty() && !host.is_empty() && !host.contains('@') => Ok(()),
        _ => Err(InvalidAddressError { address: address.to_string(), backtrace: Backtrace::capture() }),
    }
}

/// A validated email message.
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
    /// Creates a message with one recipient.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidAddressError`] if an address is invalid.
    pub fn new(from: impl AsRef<str>, to: impl AsRef<str>) -> Result<Self, InvalidAddressError> {
        Self::builder(from, to).build()
    }

    /// Starts composing a message.
    pub fn builder(from: impl AsRef<str>, to: impl AsRef<str>) -> MessageBuilder {
        MessageBuilder {
            message: Message {
                from: from.as_ref().to_string(),
                to: vec![to.as_ref().to_string()],
                cc: Vec::new(),
                bcc: Vec::new(),
                reply_to: None,
                subject: String::new(),
                body: String::new(),
                headers: Vec::new(),
            },
        }
    }

    /// Renders the message as text.
    pub fn render(&self) -> String {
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
}

/// Composes a [`Message`]. Created by [`Message::builder`].
#[derive(Debug, Clone)]
pub struct MessageBuilder {
    message: Message,
}

impl MessageBuilder {
    /// Adds a `To` recipient.
    pub fn to(mut self, address: impl AsRef<str>) -> Self {
        self.message.to.push(address.as_ref().to_string());
        self
    }

    /// Adds a `Cc` recipient.
    pub fn cc(mut self, address: impl AsRef<str>) -> Self {
        self.message.cc.push(address.as_ref().to_string());
        self
    }

    /// Adds a `Bcc` recipient.
    pub fn bcc(mut self, address: impl AsRef<str>) -> Self {
        self.message.bcc.push(address.as_ref().to_string());
        self
    }

    /// Sets the `Reply-To` address.
    pub fn reply_to(mut self, address: impl AsRef<str>) -> Self {
        self.message.reply_to = Some(address.as_ref().to_string());
        self
    }

    /// Sets the subject.
    pub fn subject(mut self, subject: impl AsRef<str>) -> Self {
        self.message.subject = subject.as_ref().to_string();
        self
    }

    /// Sets the body.
    pub fn body(mut self, body: impl AsRef<str>) -> Self {
        self.message.body = body.as_ref().to_string();
        self
    }

    /// Adds a custom header.
    pub fn header(mut self, name: impl AsRef<str>, value: impl AsRef<str>) -> Self {
        self.message.headers.push((name.as_ref().to_string(), value.as_ref().to_string()));
        self
    }

    /// Validates every address and returns the message.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidAddressError`] for the first invalid address.
    pub fn build(self) -> Result<Message, InvalidAddressError> {
        let m = &self.message;
        check(&m.from)?;
        for address in m.to.iter().chain(&m.cc).chain(&m.bcc).chain(&m.reply_to) {
            check(address)?;
        }
        Ok(self.message)
    }
}
