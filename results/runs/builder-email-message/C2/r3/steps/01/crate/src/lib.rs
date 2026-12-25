//! Compose plain email messages.
//!
//! A [`Message`] has a sender and at least one `To` recipient. Optional parts
//! (more recipients, `Cc`, `Bcc`, `Reply-To`, a subject, a body, and custom
//! headers) are set through a [`MessageBuilder`]. Every address is validated
//! when the message is created, so a finished `Message` is always valid and can
//! be turned into text with [`Message::render`].
//!
//! # Examples
//!
//! ```
//! use mailcompose::Message;
//!
//! let message = Message::builder("alice@example.com", "bob@example.com")
//!     .cc("carol@example.com")
//!     .subject("Lunch?")
//!     .body("Noon at the usual place?")
//!     .build()?;
//!
//! assert_eq!(
//!     message.render(),
//!     "From: alice@example.com\n\
//!      To: bob@example.com\n\
//!      Cc: carol@example.com\n\
//!      Subject: Lunch?\n\
//!      \n\
//!      Noon at the usual place?",
//! );
//! # Ok::<(), mailcompose::MessageError>(())
//! ```
//!
//! Invalid addresses are rejected:
//!
//! ```
//! use mailcompose::Message;
//!
//! let err = Message::new("alice@example.com", "not-an-address").unwrap_err();
//! assert!(err.is_invalid_address());
//! ```

mod error;
mod message;

pub use error::MessageError;
pub use message::{Message, MessageBuilder};
