//! User lookups for our web applications.

pub mod db;
mod service;

pub use db::UserRecord;
pub use service::UserService;
