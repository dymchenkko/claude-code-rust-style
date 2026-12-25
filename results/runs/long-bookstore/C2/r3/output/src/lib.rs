//! An online bookstore library.
//!
//! This crate provides the building blocks for an online bookstore:
//!
//! - [`Isbn`], a validated ISBN-13, created with [`Isbn::parse`].
//! - [`Catalog`], a collection of [`Book`]s keyed by ISBN.
//! - [`Cart`], a shopping cart of ISBNs and quantities, priced against a
//!   [`Catalog`].
//! - [`Discount`], the extension point for discounts, with the built-in
//!   [`AuthorDiscount`] and [`BulkDiscount`].
//! - [`PriceCalculator`], which prices a cart with the best applicable
//!   discount.
//! - [`Inventory`], which tracks stock and checks carts out into
//!   [`Order`]s.
//! - [`Bookstore`], which ties these together and can be shared across
//!   threads to place orders concurrently.
//!
//! # Example
//!
//! ```
//! use bookshop::{Catalog, Isbn};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let isbn = Isbn::parse("978-0-306-40615-7")?;
//!
//! let mut catalog = Catalog::new();
//! catalog.add(isbn.clone(), "Signal Processing", "A. Author", 4_999)?;
//!
//! let book = catalog.get(&isbn).expect("book was just added");
//! assert_eq!(book.title(), "Signal Processing");
//! assert_eq!(book.price_cents(), 4_999);
//! assert_eq!(isbn.to_string(), "9780306406157");
//! # Ok(())
//! # }
//! ```

mod bookstore;
mod cart;
mod catalog;
mod discount;
mod inventory;
mod isbn;
mod pricing;

pub use bookstore::{Bookstore, PlaceOrderError};
pub use cart::{AddToCartError, Cart, CartLine, SubtotalError};
pub use catalog::{AddBookError, Book, Catalog};
pub use discount::{AuthorDiscount, BulkDiscount, Discount, InvalidPercentError, PricingContext};
pub use inventory::{CheckoutError, Inventory, Order, OrderLine, RestockError, Shortage};
pub use isbn::{Isbn, ParseIsbnError};
pub use pricing::PriceCalculator;
