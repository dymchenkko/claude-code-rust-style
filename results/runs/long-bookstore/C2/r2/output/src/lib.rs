//! An online bookstore library.
//!
//! This crate currently provides:
//!
//! - [`Isbn`], a validated ISBN-13, parsed with [`Isbn::parse`].
//! - [`Catalog`], a collection of [`Book`]s keyed by ISBN.
//! - [`Cart`], a shopping cart of ISBNs and quantities, priced against a [`Catalog`].
//! - [`Discount`], an extensible discount rule, with built-in [`AuthorDiscount`] and
//!   [`BulkDiscount`].
//! - [`PriceCalculator`], which applies the best discount to a cart.
//! - [`Inventory`], stock levels per ISBN, with [`Inventory::checkout`] producing an [`Order`].
//! - [`Bookstore`], which ties these together and can be shared across threads.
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
mod discount;
mod inventory;
mod isbn;
mod pricing;
mod store;

pub use cart::{Cart, CartLine, QuantityOverflowError, SubtotalError};
pub use catalog::{Book, Catalog, DuplicateIsbnError};
pub use discount::{AuthorDiscount, BulkDiscount, Discount, InvalidPercentError};
pub use inventory::{InsufficientStockError, Inventory, Order, OrderLine, StockOverflowError};
pub use isbn::{Isbn, IsbnError};
pub use pricing::PriceCalculator;
pub use store::{Bookstore, PlaceOrderError};
