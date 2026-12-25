//! User lookups for our web applications.
//!
//! [`UserService`] wraps a [`db::ConnectionPool`] and caches users in memory, so
//! repeated lookups of the same id are served without another database round trip.
//! The service is `Send + Sync + Clone`; clones share one pool and one cache, so a
//! single instance can be handed to request handlers on any number of threads.
//!
//! # Examples
//!
//! ```
//! use userstore::UserService;
//! use userstore::db::ConnectionPool;
//!
//! let (pool, stats) = ConnectionPool::open([(1, "ada".to_string())]);
//! let users = UserService::new(pool);
//!
//! assert_eq!(users.find_user(1).map(|u| u.name), Some("ada".to_string()));
//! assert_eq!(users.find_user(1).map(|u| u.name), Some("ada".to_string()));
//! assert_eq!(stats.queries(), 1); // second lookup came from the cache
//! ```

pub mod db;

mod service;

#[doc(inline)]
pub use service::UserService;
