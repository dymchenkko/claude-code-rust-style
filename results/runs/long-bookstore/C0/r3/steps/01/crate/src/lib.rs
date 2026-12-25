//! An online bookstore library.
//!
//! - [`Isbn`]: a validated ISBN-13.
//! - [`Catalog`]: the set of books the shop sells, keyed by ISBN.

mod catalog;
mod isbn;

pub use catalog::{Book, Catalog, CatalogError};
pub use isbn::{Isbn, IsbnError};
