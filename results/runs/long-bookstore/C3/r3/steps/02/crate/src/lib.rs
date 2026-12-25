//! Core domain types for an online bookstore.
//!
//! The crate currently provides two building blocks:
//!
//! - [`Isbn`], a validated ISBN-13, parsed with [`Isbn::parse`]. Parsing
//!   failures are reported as [`IsbnError`], which tells callers whether the
//!   input had the wrong length, contained an invalid character, or failed the
//!   checksum.
//! - [`Catalog`], an in-memory collection of [`Book`]s keyed by ISBN. Adding a
//!   book whose ISBN is already present fails with [`AddError`].
//! - [`Cart`], a shopping cart holding quantities of ISBNs. Its subtotal is
//!   priced against a [`Catalog`] and fails with [`SubtotalError`] if a book
//!   is missing from the catalog.
//!
//! # Examples
//!
//! ```
//! use bookshop::{Cart, Catalog, Isbn};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let isbn = Isbn::parse("978-0-306-40615-7")?;
//! assert_eq!(isbn.to_string(), "9780306406157");
//!
//! let mut catalog = Catalog::new();
//! catalog.add(isbn, "Signal Processing", "A. Author", 4_999)?;
//!
//! let book = catalog.get(&isbn).expect("book was just added");
//! assert_eq!(book.title(), "Signal Processing");
//! assert_eq!(book.price_cents(), 4_999);
//! assert_eq!(catalog.books_by("A. Author").count(), 1);
//!
//! let mut cart = Cart::new();
//! cart.add(isbn, 2)?;
//! assert_eq!(cart.item_count(), 2);
//! assert_eq!(cart.subtotal_cents(&catalog)?, 9_998);
//! # Ok(())
//! # }
//! ```

mod cart;
mod catalog;
mod isbn;

#[doc(inline)]
pub use cart::{Cart, Line, QuantityError, SubtotalError};
#[doc(inline)]
pub use catalog::{AddError, Book, Catalog};
#[doc(inline)]
pub use isbn::{Isbn, IsbnError};
