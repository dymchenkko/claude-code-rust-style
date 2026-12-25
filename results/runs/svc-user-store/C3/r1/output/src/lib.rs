//! User lookups for our web applications.
//!
//! [`UserService`] is the main entry point: it wraps a [`db::ConnectionPool`] and caches
//! fetched users in memory so repeated lookups avoid slow database queries.

pub mod db;
mod service;

#[doc(inline)]
pub use service::UserService;
