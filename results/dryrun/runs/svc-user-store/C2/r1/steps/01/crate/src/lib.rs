//! User lookups for our web applications.
//!
//! The entry point is [`UserService`], a thread-safe, cached front for the
//! database access layer in [`db`].
//!
//! # Examples
//!
//! ```
//! use userstore::UserService;
//! use userstore::db::ConnectionPool;
//!
//! let (pool, stats) = ConnectionPool::open([(1, "Ada".to_string())]);
//! let users = UserService::new(pool);
//!
//! assert_eq!(users.find_user(1).map(|u| u.name), Some("Ada".to_string()));
//! assert_eq!(users.find_user(1).map(|u| u.name), Some("Ada".to_string()));
//! assert_eq!(stats.queries(), 1); // the second lookup was served from the cache
//! ```

pub mod db;
mod service;

pub use db::UserRecord;
pub use service::UserService;
