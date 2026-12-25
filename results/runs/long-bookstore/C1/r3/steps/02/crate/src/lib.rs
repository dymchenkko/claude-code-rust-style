//! An online bookstore library.
//!
//! Provides validated ISBN-13 handling ([`Isbn`]), an in-memory book
//! [`Catalog`] and a shopping [`Cart`].

mod cart;
mod catalog;
mod isbn;

pub use cart::{Cart, CartLine, QuantityOverflowError, SubtotalError};
pub use catalog::{Book, Catalog, DuplicateIsbnError};
pub use isbn::{Isbn, ParseIsbnError};
