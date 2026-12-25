//! Compose plain email messages.
//!
//! The crate has two main types:
//!
//! - [`Address`], an email address that is checked when it is created, and
//! - [`Message`], a message with a sender, one or more recipients, and
//!   optional `Cc`, `Bcc`, `Reply-To`, subject, body and custom headers.
//!
//! Addresses are validated when parsed, and headers when a message is built.
//! A `Message` you hold is therefore always valid and can be rendered without
//! failing.
//!
//! # Composing a message
//!
//! [`Message::new`] covers the simplest case: one sender, one recipient, and
//! nothing else. For anything more, use [`Message::builder`]:
//!
//! ```
//! use mailcompose::{Address, Message};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let message = Message::builder("alice@example.com".parse()?, "bob@example.com".parse()?)
//!     .cc("carol@example.com".parse()?)
//!     .subject("Lunch")
//!     .body("Noon at the usual place?\n")
//!     .build()?;
//!
//! assert_eq!(
//!     message.render(),
//!     "From: alice@example.com\n\
//!      To: bob@example.com\n\
//!      Cc: carol@example.com\n\
//!      Subject: Lunch\n\
//!      \n\
//!      Noon at the usual place?\n",
//! );
//! # Ok(())
//! # }
//! ```
//!
//! # Rendered format
//!
//! [`Message::render`] writes one header per line, each ending in `\n`, in
//! this order:
//!
//! 1. `From`
//! 2. `To`, with all recipients joined by `, `
//! 3. `Cc`, only if there are `Cc` recipients
//! 4. `Reply-To`, only if set
//! 5. `Subject`, always present (empty by default)
//! 6. custom headers as `Name: value`, in the order they were added
//!
//! An empty line follows, then the body exactly as given. `Bcc` recipients
//! are never rendered; they are available through [`Message::bcc`] for the
//! code that delivers the message.

mod address;
mod message;

#[doc(inline)]
pub use address::{Address, AddressError};
#[doc(inline)]
pub use message::{HeaderError, Message, MessageBuilder};
