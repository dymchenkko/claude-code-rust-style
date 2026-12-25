//! Operational alerts.
//!
//! Implement [`transport::Transport`] for a delivery channel (email, chat,
//! SMS, ...) and wrap it in a [`Notifier`] to get duplicate suppression and a
//! single retry on failure.

mod notifier;
pub mod transport;

#[doc(inline)]
pub use notifier::Notifier;
