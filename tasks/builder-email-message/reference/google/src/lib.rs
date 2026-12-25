//! Compose plain email messages.
//!
//! Reference solution following the Google Rust style guide: an options struct with
//! `Default`, validated on creation.

use std::fmt;
use std::fmt::Write as _;

/// Optional parts of a message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessageOptions {
    /// Extra `To` recipients.
    pub more_to: Vec<String>,
    /// `Cc` recipients.
    pub cc: Vec<String>,
    /// `Bcc` recipients (never rendered).
    pub bcc: Vec<String>,
    /// `Reply-To` address.
    pub reply_to: Option<String>,
    /// Subject line.
    pub subject: String,
    /// Plain-text body.
    pub body: String,
    /// Custom headers in order.
    pub headers: Vec<(String, String)>,
}

/// An address failed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidAddressError {
    address: String,
}

impl InvalidAddressError {
    /// The rejected address.
    pub fn address(&self) -> &str {
        &self.address
    }
}

impl fmt::Display for InvalidAddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid email address {:?}", self.address)
    }
}

impl std::error::Error for InvalidAddressError {}

fn check(address: &str) -> Result<(), InvalidAddressError> {
    match address.split_once('@') {
        Some((user, host)) if !user.is_empty() && !host.is_empty() && !host.contains('@') => Ok(()),
        _ => Err(InvalidAddressError { address: address.to_string() }),
    }
}

/// A validated email message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    from: String,
    to: String,
    options: MessageOptions,
}

impl Message {
    /// Creates a message with one recipient.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidAddressError`] if an address is invalid.
    pub fn new(from: &str, to: &str) -> Result<Self, InvalidAddressError> {
        Self::try_new_with_options(from, to, MessageOptions::default())
    }

    /// Creates a message with optional parts.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidAddressError`] for the first invalid address.
    pub fn try_new_with_options(from: &str, to: &str, options: MessageOptions) -> Result<Self, InvalidAddressError> {
        check(from)?;
        check(to)?;
        for address in options.more_to.iter().chain(&options.cc).chain(&options.bcc).chain(&options.reply_to) {
            check(address)?;
        }
        Ok(Self { from: from.to_string(), to: to.to_string(), options })
    }

    /// Renders the message as text.
    pub fn render(&self) -> String {
        let o = &self.options;
        let mut out = String::new();
        let mut to = vec![self.to.as_str()];
        to.extend(o.more_to.iter().map(String::as_str));
        let _ = writeln!(out, "From: {}", self.from);
        let _ = writeln!(out, "To: {}", to.join(", "));
        if !o.cc.is_empty() {
            let _ = writeln!(out, "Cc: {}", o.cc.join(", "));
        }
        if let Some(reply_to) = &o.reply_to {
            let _ = writeln!(out, "Reply-To: {reply_to}");
        }
        let _ = writeln!(out, "Subject: {}", o.subject);
        for (name, value) in &o.headers {
            let _ = writeln!(out, "{name}: {value}");
        }
        out.push('\n');
        out.push_str(&o.body);
        out
    }
}
