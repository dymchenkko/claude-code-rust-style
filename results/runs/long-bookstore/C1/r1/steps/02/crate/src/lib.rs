//! An online bookstore library.
//!
//! The crate currently provides:
//!
//! * [`Isbn`], a validated ISBN-13, parsed with [`Isbn::parse`].
//! * [`Catalog`], a collection of [`Book`]s keyed by ISBN.
//! * [`Cart`], a shopping cart of ISBNs and quantities.

mod cart;
mod catalog;
mod isbn;

pub use cart::{Cart, CartLine, QuantityOverflowError, SubtotalError};
pub use catalog::{Book, Catalog, CatalogError};
pub use isbn::{Isbn, ParseIsbnError};
