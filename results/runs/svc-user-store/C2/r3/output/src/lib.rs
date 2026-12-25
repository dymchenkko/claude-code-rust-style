//! User lookups for our web applications.
//!
//! [`UserService`] wraps a [`db::ConnectionPool`] with a thread-safe in-memory cache,
//! so one service can be shared by all request handler threads.

#[expect(clippy::must_use_candidate, reason = "provided module; must not be modified")]
pub mod db;
mod service;

pub use service::UserService;
