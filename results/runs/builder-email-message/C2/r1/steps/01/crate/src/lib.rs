//! Compose plain email messages.
//!
//! The central type is [`Message`]. You create a simple message with
//! [`Message::new`], or one with optional parts (more recipients, `Cc`,
//! `Bcc`, `Reply-To`, a subject, a body, custom headers) with
//! [`Message::builder`]. Then you turn it into text with [`Message::render`].
//!
//! Every address is checked when the message is created, so a [`Message`]
//! you hold is always valid and always renders.
//!
//! # Examples
//!
//! ```
//! use mailcompose::Message;
//!
//! let message = Message::builder("alice@example.com", "bob@example.com")
//!     .cc("carol@example.com")
//!     .subject("Lunch")
//!     .body("Noon?")
//!     .build()?;
//!
//! assert_eq!(
//!     message.render(),
//!     "From: alice@example.com\n\
//!      To: bob@example.com\n\
//!      Cc: carol@example.com\n\
//!      Subject: Lunch\n\
//!      \n\
//!      Noon?",
//! );
//! # Ok::<(), mailcompose::MessageError>(())
//! ```

mod address;
mod error;
mod message;

pub use address::Address;
pub use error::{AddressError, MessageError};
pub use message::{Message, MessageBuilder};
