//! Operational alerts.
//!
//! Implement [`transport::Transport`] for your delivery channel (email, chat,
//! SMS, ...) and wrap it in a [`Notifier`] to get deduplicated, retried
//! delivery that can be shared between threads.

mod notifier;
pub mod transport;

#[doc(inline)]
pub use notifier::Notifier;
