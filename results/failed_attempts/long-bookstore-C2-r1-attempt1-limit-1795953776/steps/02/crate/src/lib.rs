//! An online bookstore library.
//!
//! This crate provides the core building blocks of an online bookstore:
//!
//! - [`Isbn`], a validated ISBN-13 identifier, parsed with [`Isbn::parse`].
//! - [`Catalog`], a collection of [`Book`]s keyed by their ISBN.
//! - [`Cart`], a shopping cart of ISBNs and quantities, priced against a [`Catalog`].
//!
//! # Examples
//!
//! ```
//! use bookshop::{Catalog, Isbn};
//!
//! let isbn = Isbn::parse("978-0-306-40615-7")?;
//! let mut catalog = Catalog::new();
//! catalog.add(isbn.clone(), "Signal Processing", "A. Author", 4_999)?;
//!
//! let book = catalog.get(&isbn).expect("book was just added");
//! assert_eq!(book.title(), "Signal Processing");
//! assert_eq!(book.price_cents(), 4_999);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod cart;
mod catalog;
mod isbn;

#[doc(inline)]
pub use cart::{Cart, CartLine, QuantityOverflowError, SubtotalError};
#[doc(inline)]
pub use catalog::{Book, Catalog, DuplicateIsbnError};
#[doc(inline)]
pub use isbn::{Isbn, IsbnError};
