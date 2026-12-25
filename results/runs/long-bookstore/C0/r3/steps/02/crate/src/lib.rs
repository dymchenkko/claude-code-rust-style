//! An online bookstore library.
//!
//! - [`Isbn`]: a validated ISBN-13.
//! - [`Catalog`]: the set of books the shop sells, keyed by ISBN.
//! - [`Cart`]: a customer's shopping cart of ISBNs and quantities.

mod cart;
mod catalog;
mod isbn;

pub use cart::{Cart, CartLine, QuantityOverflow, SubtotalError};
pub use catalog::{Book, Catalog, CatalogError};
pub use isbn::{Isbn, IsbnError};
