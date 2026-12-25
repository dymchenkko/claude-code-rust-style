//! User lookups for our web applications.

pub mod db;
mod service;

pub use db::{ConnectionPool, UserRecord};
pub use service::UserService;
