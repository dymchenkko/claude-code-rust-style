//! An online bookstore library.

pub mod catalog;
pub mod isbn;

pub use catalog::{Book, Catalog, CatalogError};
pub use isbn::{Isbn, IsbnError};
