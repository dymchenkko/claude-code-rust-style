//! Operational alerts.
//!
//! Implement [`transport::Transport`] for a delivery channel (email, chat,
//! SMS, ...) and wrap it in a [`Notifier`], which deduplicates repeated
//! alerts and retries failed sends.

mod notifier;
pub mod transport;

#[doc(inline)]
pub use notifier::Notifier;
