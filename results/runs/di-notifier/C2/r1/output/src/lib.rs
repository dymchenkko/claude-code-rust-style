//! Operational alerts.
//!
//! Implement [`Transport`](transport::Transport) for a delivery channel (email, chat, SMS, ...)
//! and hand it to a [`Notifier`], which adds de-duplication, a single retry, and delivery
//! accounting on top of it.

mod notifier;
// `transport` is provided as-is and documents its errors on the type rather than the method.
#[allow(clippy::missing_errors_doc)]
pub mod transport;

pub use notifier::{Notifier, NotifyError};
