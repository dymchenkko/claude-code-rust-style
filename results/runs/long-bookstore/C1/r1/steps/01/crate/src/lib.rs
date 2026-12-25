//! An online bookstore library.
//!
//! The crate currently provides:
//!
//! * [`Isbn`], a validated ISBN-13, parsed with [`Isbn::parse`].
//! * [`Catalog`], a collection of [`Book`]s keyed by ISBN.

mod catalog;
mod isbn;

pub use catalog::{Book, Catalog, CatalogError};
pub use isbn::{Isbn, ParseIsbnError};
