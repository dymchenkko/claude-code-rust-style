//! An online bookstore library.
//!
//! Provides validated ISBN-13 handling ([`Isbn`]), an in-memory book
//! [`Catalog`], a shopping [`Cart`], and pricing with pluggable
//! [`Discount`]s via [`PriceCalculator`].

mod cart;
mod catalog;
mod discount;
mod isbn;
mod pricing;

pub use cart::{Cart, CartLine, QuantityOverflowError, SubtotalError};
pub use catalog::{Book, Catalog, DuplicateIsbnError};
pub use discount::{AuthorDiscount, BulkDiscount, Discount};
pub use isbn::{Isbn, ParseIsbnError};
pub use pricing::PriceCalculator;
