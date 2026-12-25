//! User lookups for our web applications.
//!
//! [`UserService`] is the entry point: it wraps a [`db::ConnectionPool`] and caches
//! users in memory so repeated lookups don't hit the database.

pub mod db;
mod service;

#[doc(inline)]
pub use service::UserService;
