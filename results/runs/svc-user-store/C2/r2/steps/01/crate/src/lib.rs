//! User lookups for our web applications.
//!
//! The entry point is [`UserService`], a cheaply cloneable, thread-safe handle that looks up
//! users through a [`db::ConnectionPool`] and caches what it has fetched.
//!
//! ```
//! use userstore::UserService;
//! use userstore::db::ConnectionPool;
//!
//! let (pool, _stats) = ConnectionPool::open([(1, "Ada".to_string())]);
//! let users = UserService::new(pool);
//!
//! assert_eq!(users.find_user(1).map(|u| u.name), Some("Ada".to_string()));
//! assert_eq!(users.find_user(2), None);
//! ```

#[expect(clippy::must_use_candidate, reason = "db.rs is provided as-is and must not be modified")]
pub mod db;

mod service;

pub use db::UserRecord;
pub use service::UserService;
