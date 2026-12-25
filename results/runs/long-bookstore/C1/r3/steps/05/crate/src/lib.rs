//! An online bookstore library.
//!
//! Provides validated ISBN-13 handling ([`Isbn`]), an in-memory book
//! [`Catalog`], a shopping [`Cart`], pricing with pluggable [`Discount`]s via
//! [`PriceCalculator`], stock tracking with checkout via [`Inventory`], and a
//! thread-safe [`Bookstore`] that ties them together.

mod bookstore;
mod cart;
mod catalog;
mod discount;
mod inventory;
mod isbn;
mod pricing;

pub use bookstore::{Bookstore, PlaceOrderError};
pub use cart::{Cart, CartLine, QuantityOverflowError, SubtotalError};
pub use catalog::{Book, Catalog, DuplicateIsbnError};
pub use discount::{AuthorDiscount, BulkDiscount, Discount};
pub use inventory::{InsufficientStockError, Inventory, Order, OrderLine, StockOverflowError};
pub use isbn::{Isbn, ParseIsbnError};
pub use pricing::PriceCalculator;
