//! Core types for an online bookstore.
//!
//! - [`Isbn`] is a validated ISBN-13. Parse one with [`Isbn::parse`]; failures
//!   are reported as an [`IsbnError`] that tells you whether the length, a
//!   character, or the checksum was wrong.
//! - [`Catalog`] stores [`Book`]s keyed by ISBN, with lookup by ISBN and by
//!   author. Adding a duplicate ISBN fails with an [`AddError`].
//! - [`Cart`] holds quantities of books by ISBN and prices them against a
//!   [`Catalog`]; a [`SubtotalError`] names any ISBNs the catalog lacks.
//!
//! # Examples
//!
//! ```
//! use bookshop::{Catalog, Isbn};
//!
//! let mut catalog = Catalog::new();
//! catalog.add(Isbn::parse("978-0-306-40615-7")?, "Signals", "A. Writer", 2_499)?;
//! catalog.add(Isbn::parse("9781861972712")?, "Noise", "A. Writer", 1_999)?;
//!
//! let titles: Vec<_> = catalog.books_by("A. Writer").map(|b| b.title()).collect();
//! assert_eq!(titles, ["Signals", "Noise"]);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod cart;
mod catalog;
mod isbn;

#[doc(inline)]
pub use cart::{Cart, CartLine, SubtotalError};
#[doc(inline)]
pub use catalog::{AddError, Book, Catalog};
#[doc(inline)]
pub use isbn::{Isbn, IsbnError};
