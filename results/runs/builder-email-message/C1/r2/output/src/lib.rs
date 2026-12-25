//! Compose plain email messages.
//!
//! A [`Message`] always has a sender and at least one `To` recipient. Simple
//! messages can be created with [`Message::new`]; messages with optional parts
//! (more recipients, `Cc`, `Bcc`, `Reply-To`, a subject, a body, custom
//! headers) are composed with [`Message::builder`].
//!
//! ```
//! use mailcompose::Message;
//!
//! # fn main() -> Result<(), mailcompose::Error> {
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
//! # Ok(())
//! # }
//! ```

mod error;
mod message;

pub use error::Error;
pub use message::{Message, MessageBuilder};
