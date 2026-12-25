//! An online bookstore library.
//!
//! - [`Isbn`]: a validated ISBN-13.
//! - [`Catalog`]: the set of books the shop sells, keyed by ISBN.
//! - [`Cart`]: a customer's shopping cart of ISBNs and quantities.
//! - [`Discount`] and [`PriceCalculator`]: pluggable discounts and the final
//!   price of a cart.
//! - [`Inventory`]: stock levels, and checkout of a cart into an [`Order`].
//! - [`Bookstore`]: all of the above behind a thread-safe interface for a
//!   web application.

mod bookstore;
mod cart;
mod catalog;
mod discount;
mod inventory;
mod isbn;

pub use bookstore::{Bookstore, PlaceOrderError};
pub use cart::{Cart, CartLine, QuantityOverflow, SubtotalError};
pub use catalog::{Book, Catalog, CatalogError};
pub use discount::{AuthorDiscount, BulkDiscount, Discount, InvalidPercent, PriceCalculator};
pub use inventory::{CheckoutError, Inventory, Order, OrderLine, StockOverflow};
pub use isbn::{Isbn, IsbnError};
