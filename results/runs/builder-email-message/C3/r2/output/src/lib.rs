//! Compose plain email messages.
//!
//! The central type is [`Message`]: a sender, one or more recipients, an
//! optional subject, an optional plain-text body and optional custom headers.
//! [`Message::render`] turns it into header-and-body text.
//!
//! Addresses are represented by [`Address`], which can only be created from
//! valid input. Because a [`Message`] is assembled from [`Address`] values and
//! [`MessageBuilder::build`] checks the remaining parts, every `Message` you
//! hold is valid.
//!
//! # Examples
//!
//! A message with only the required parts:
//!
//! ```
//! use mailcompose::{Address, Message};
//!
//! # fn main() -> Result<(), mailcompose::Error> {
//! let from: Address = "alice@example.com".parse()?;
//! let to: Address = "bob@example.com".parse()?;
//!
//! let message = Message::new(from, to);
//! assert_eq!(
//!     message.render(),
//!     "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n",
//! );
//! # Ok(())
//! # }
//! ```
//!
//! A message with optional parts, built with [`Message::builder`]:
//!
//! ```
//! use mailcompose::{Address, Message};
//!
//! # fn main() -> Result<(), mailcompose::Error> {
//! let message = Message::builder("alice@example.com".parse()?, "bob@example.com".parse()?)
//!     .cc("carol@example.com".parse()?)
//!     .bcc("audit@example.com".parse()?)
//!     .subject("Quarterly report")
//!     .body("Please find the numbers below.\n")
//!     .header("X-Priority", "1")
//!     .build()?;
//!
//! assert_eq!(
//!     message.render(),
//!     "From: alice@example.com\n\
//!      To: bob@example.com\n\
//!      Cc: carol@example.com\n\
//!      Subject: Quarterly report\n\
//!      X-Priority: 1\n\
//!      \n\
//!      Please find the numbers below.\n",
//! );
//! # Ok(())
//! # }
//! ```

mod address;
mod error;
mod message;

#[doc(inline)]
pub use address::Address;
#[doc(inline)]
pub use error::Error;
#[doc(inline)]
pub use message::{Message, MessageBuilder};
