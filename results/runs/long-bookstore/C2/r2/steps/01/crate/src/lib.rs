//! An online bookstore library.
//!
//! This crate currently provides:
//!
//! - [`Isbn`], a validated ISBN-13, parsed with [`Isbn::parse`].
//! - [`Catalog`], a collection of [`Book`]s keyed by ISBN.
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

mod catalog;
mod isbn;

pub use catalog::{Book, Catalog, DuplicateIsbnError};
pub use isbn::{Isbn, IsbnError};
