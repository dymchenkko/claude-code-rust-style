//! Compose plain email messages.
//!
//! A [`Message`] has a sender, at least one `To` recipient, and optional
//! `Cc`/`Bcc` recipients, a `Reply-To` address, a subject, a plain-text body,
//! and custom headers. Every message is validated when it is created, so a
//! [`Message`] value is always well-formed and can be rendered with
//! [`Message::render`].
//!
//! # Examples
//!
//! The simplest message has one sender and one recipient:
//!
//! ```
//! use mailcompose::Message;
//!
//! let msg = Message::new("alice@example.com", "bob@example.com")?;
//! assert_eq!(
//!     msg.render(),
//!     "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n",
//! );
//! # Ok::<(), mailcompose::MessageError>(())
//! ```
//!
//! Use [`Message::builder`] to add any combination of optional parts:
//!
//! ```
//! use mailcompose::Message;
//!
//! let msg = Message::builder("alice@example.com", "bob@example.com")
//!     .to("carol@example.com")
//!     .cc("dave@example.com")
//!     .bcc("audit@example.com")
//!     .reply_to("support@example.com")
//!     .subject("Quarterly report")
//!     .header("X-Priority", "1")
//!     .body("Please find the numbers below.")
//!     .build()?;
//!
//! assert_eq!(
//!     msg.render(),
//!     "From: alice@example.com\n\
//!      To: bob@example.com, carol@example.com\n\
//!      Cc: dave@example.com\n\
//!      Reply-To: support@example.com\n\
//!      Subject: Quarterly report\n\
//!      X-Priority: 1\n\
//!      \n\
//!      Please find the numbers below.",
//! );
//! # Ok::<(), mailcompose::MessageError>(())
//! ```

mod error;
mod message;

pub use error::MessageError;
pub use message::{Message, MessageBuilder};
