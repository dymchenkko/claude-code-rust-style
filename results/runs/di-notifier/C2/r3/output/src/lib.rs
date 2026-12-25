//! Operational alerts.
//!
//! Implement [`Transport`](transport::Transport) for a delivery channel (email,
//! chat, SMS, ...) and wrap it in a [`Notifier`], which adds de-duplication and
//! a single retry on failure.
//!
//! ```
//! use notifier::Notifier;
//! use notifier::transport::{Transport, TransportError};
//!
//! struct Stdout;
//!
//! impl Transport for Stdout {
//!     fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
//!         println!("to {recipient}: {message}");
//!         Ok(())
//!     }
//! }
//!
//! let notifier = Notifier::new(Stdout);
//! notifier.notify("oncall", "disk full")?;
//! notifier.notify("oncall", "disk full")?; // already delivered, skipped
//! assert_eq!(notifier.sent_count(), 1);
//! # Ok::<(), notifier::NotifyError>(())
//! ```

mod notifier;
#[expect(clippy::missing_errors_doc, reason = "transport.rs is provided and must not be modified")]
pub mod transport;

pub use notifier::{Notifier, NotifyError};
