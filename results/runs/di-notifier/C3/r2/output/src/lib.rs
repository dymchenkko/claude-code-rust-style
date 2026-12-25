//! Operational alerts.
//!
//! Implement [`transport::Transport`] for a delivery channel (email, chat,
//! SMS, ...) and hand it to a [`Notifier`], which deduplicates alerts and
//! retries failed deliveries.

mod notifier;
pub mod transport;

#[doc(inline)]
pub use notifier::Notifier;
