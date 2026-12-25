//! Operational alerts.

pub mod transport;

use std::collections::HashSet;
use std::sync::Mutex;

use transport::{Transport, TransportError};

/// Sends alerts through a transport, skipping duplicates.
#[derive(Debug)]
pub struct Notifier<T> {
    transport: T,
    delivered: Mutex<HashSet<(String, String)>>,
}

impl<T: Transport> Notifier<T> {
    /// Creates a notifier that owns `transport`.
    pub fn new(transport: T) -> Self {
        Self { transport, delivered: Mutex::new(HashSet::new()) }
    }

    /// Sends `message` to `recipient` unless it was already delivered.
    ///
    /// # Errors
    ///
    /// Returns the transport's error if both the attempt and one retry fail.
    pub fn notify(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let key = (recipient.to_string(), message.to_string());
        if self.delivered.lock().expect("notifier lock poisoned").contains(&key) {
            return Ok(());
        }
        self.transport
            .send(recipient, message)
            .or_else(|_| self.transport.send(recipient, message))?;
        self.delivered.lock().expect("notifier lock poisoned").insert(key);
        Ok(())
    }

    /// Number of messages delivered.
    pub fn sent_count(&self) -> usize {
        self.delivered.lock().expect("notifier lock poisoned").len()
    }
}
