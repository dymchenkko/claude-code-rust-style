//! An online bookstore library.
//!
//! Books are identified by an [`Isbn`], a validated ISBN-13. A [`Catalog`]
//! holds the books on sale, each with a title, author and price in cents.
//! A [`Cart`] collects the copies a customer wants and is priced against a
//! catalog. A [`PriceCalculator`] applies the best of its registered
//! [`Discount`]s; [`AuthorDiscount`] and [`BulkDiscount`] are built in, and
//! you can implement [`Discount`] for your own types.
//! An [`Inventory`] tracks stock and turns a cart into an [`Order`] at
//! checkout.
//!
//! [`Bookstore`] combines a catalog, inventory and price calculator behind a
//! thread-safe handle for use from concurrent request handlers.
//!
//! # Examples
//!
//! ```
//! use bookshop::{Catalog, Isbn};
//!
//! let mut catalog = Catalog::new();
//! let isbn: Isbn = "978-0-306-40615-7".parse()?;
//! catalog.add(isbn, "Signal Processing", "A. Author", 4_999)?;
//!
//! assert!(catalog.contains(&isbn));
//! assert_eq!(catalog.books_by("A. Author").count(), 1);
//!
//! // Adding the same ISBN twice fails.
//! let err = catalog.add(isbn, "Other", "B. Author", 100).unwrap_err();
//! assert!(err.is_duplicate());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod cart;
mod catalog;
mod discount;
mod error;
mod inventory;
mod isbn;
mod order;
mod store;

#[doc(inline)]
pub use cart::{Cart, QuantityError, SubtotalError};
#[doc(inline)]
pub use catalog::{AddError, Book, Catalog};
#[doc(inline)]
pub use discount::{AuthorDiscount, BulkDiscount, Discount, PercentError, PriceCalculator};
#[doc(inline)]
pub use inventory::{Inventory, RestockError, StockError};
#[doc(inline)]
pub use isbn::{Isbn, IsbnError};
#[doc(inline)]
pub use order::Order;
#[doc(inline)]
pub use store::{Bookstore, OrderError};
