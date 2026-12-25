//! An online bookstore library.
//!
//! Provides validated ISBN-13 handling ([`Isbn`]) and an in-memory book
//! [`Catalog`].

mod catalog;
mod isbn;

pub use catalog::{Book, Catalog, DuplicateIsbnError};
pub use isbn::{Isbn, ParseIsbnError};
