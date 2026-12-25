//! An online bookstore library.
//!
//! This crate provides the basic building blocks of a bookstore:
//!
//! - [`Isbn`], a validated ISBN-13, parsed with [`Isbn::parse`].
//! - [`Catalog`], a collection of [`Book`]s keyed by ISBN.
//! - [`Cart`], the books a customer intends to buy, priced against a [`Catalog`].
//! - [`Discount`]s, applied by a [`PriceCalculator`] to get a cart's total.
//! - [`Inventory`], stock levels, with [`Inventory::checkout`] turning a cart into an [`Order`].
//! - [`Bookstore`], which ties these together and can be shared between threads.
//!
//! # Example
//!
//! ```
//! use bookshop::{Catalog, Isbn};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let isbn = Isbn::parse("978-0-306-40615-7")?;
//! let mut catalog = Catalog::new();
//! catalog.add(isbn.clone(), "Signals", "A. Author", 2_499)?;
//!
//! let book = catalog.get(&isbn).expect("book was just added");
//! assert_eq!(book.title(), "Signals");
//! assert_eq!(book.price_cents(), 2_499);
//! # Ok(())
//! # }
//! ```

mod bookstore;
mod cart;
mod catalog;
mod discount;
mod inventory;
mod isbn;

pub use bookstore::{Bookstore, PlaceOrderError};
pub use cart::{Cart, CartLine, QuantityOverflowError, SubtotalError};
pub use catalog::{Book, Catalog, DuplicateIsbnError};
pub use discount::{AuthorDiscount, BulkDiscount, Discount, InvalidPercentError, PriceCalculator};
pub use inventory::{Inventory, Order, OrderLine, OutOfStockError, RestockOverflowError, Shortage};
pub use isbn::{Isbn, ParseIsbnError};
