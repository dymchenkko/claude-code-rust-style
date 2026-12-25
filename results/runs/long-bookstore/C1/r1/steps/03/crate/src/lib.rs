//! An online bookstore library.
//!
//! The crate currently provides:
//!
//! * [`Isbn`], a validated ISBN-13, parsed with [`Isbn::parse`].
//! * [`Catalog`], a collection of [`Book`]s keyed by ISBN.
//! * [`Cart`], a shopping cart of ISBNs and quantities.
//! * [`Discount`], an extensible discount rule, with the built-in
//!   [`AuthorDiscount`] and [`BulkDiscount`].
//! * [`PriceCalculator`], which totals a cart after the best discount.

mod cart;
mod catalog;
mod discount;
mod isbn;
mod pricing;

pub use cart::{Cart, CartLine, QuantityOverflowError, SubtotalError};
pub use catalog::{Book, Catalog, CatalogError};
pub use discount::{AuthorDiscount, BulkDiscount, Discount, InvalidPercentError};
pub use isbn::{Isbn, ParseIsbnError};
pub use pricing::PriceCalculator;
