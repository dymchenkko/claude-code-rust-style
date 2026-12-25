//! User lookups for our web applications.
//!
//! Use [`UserService`] to look up users by id. It caches found users in memory and can be
//! shared by request handlers running on many threads.

#[expect(
    clippy::must_use_candidate,
    reason = "`db` is a provided module that must not be modified"
)]
pub mod db;
mod service;

pub use service::UserService;
