//! Compose plain email messages.
//!
//! A [`Message`] has a sender, at least one `To` recipient, and optional
//! `Cc`/`Bcc` recipients, a `Reply-To` address, a subject, a plain-text body
//! and custom headers. Every address is an [`Address`], which is validated
//! when it is created, so a finished `Message` is always valid.
//!
//! [`Message::render`] turns a message into text with one header per line,
//! followed by an empty line and the body. `Bcc` recipients are never
//! rendered.
//!
//! # Examples
//!
//! The minimal message:
//!
//! ```
//! use mailcompose::{Address, Message};
//!
//! let msg = Message::new(
//!     Address::new("alice@example.com")?,
//!     Address::new("bob@example.com")?,
//! );
//! assert_eq!(
//!     msg.render(),
//!     "From: alice@example.com\nTo: bob@example.com\nSubject: \n\n",
//! );
//! # Ok::<(), mailcompose::AddressError>(())
//! ```
//!
//! Optional parts are added through [`Message::builder`]:
//!
//! ```
//! use mailcompose::{Address, Message};
//!
//! let msg = Message::builder(
//!     Address::new("alice@example.com")?,
//!     Address::new("bob@example.com")?,
//! )
//! .bcc(Address::new("audit@example.com")?)
//! .reply_to(Address::new("team@example.com")?)
//! .subject("Status")
//! .header("X-Priority", "1")
//! .body("All good.")
//! .build()?;
//!
//! assert!(!msg.render().contains("audit@example.com"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod address;
mod message;

#[doc(inline)]
pub use address::{Address, AddressError};
#[doc(inline)]
pub use message::{HeaderError, Message, MessageBuilder};
