//! An online bookstore library.

pub mod catalog;
pub mod isbn;

pub use catalog::{AddBookError, Book, Catalog};
pub use isbn::{Isbn, ParseIsbnError};
