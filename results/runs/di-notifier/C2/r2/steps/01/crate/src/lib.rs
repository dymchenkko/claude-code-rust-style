//! Operational alerts.
//!
//! Implement [`Transport`](transport::Transport) for a delivery channel
//! (email, chat, SMS, ...) and wrap it in a [`Notifier`], which adds
//! de-duplication, a single retry and delivery accounting.

mod notifier;
pub mod transport;

pub use notifier::{NotifyError, Notifier};
