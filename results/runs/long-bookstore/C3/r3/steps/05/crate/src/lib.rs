//! Core domain types for an online bookstore.
//!
//! The crate provides these building blocks:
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
//! - [`Discount`], a trait for anything that takes cents off a cart, with the
//!   built-in [`AuthorDiscount`] and [`BulkDiscount`]. A [`PriceCalculator`]
//!   applies the single best of its discounts to a cart's subtotal.
//! - [`Inventory`], stock levels per ISBN. Checking out a cart removes its
//!   copies from stock atomically and returns an [`Order`], or fails with
//!   [`StockError`] if any book is short.
//! - [`Bookstore`], which combines a catalog, an inventory and a price
//!   calculator into one handle that many threads can place orders through
//!   at once.
//!
//! # Examples
//!
//! ```
//! use bookshop::{Bookstore, BulkDiscount, Cart, Catalog, Inventory, Isbn, PriceCalculator};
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
//!
//! let mut pricing = PriceCalculator::new();
//! pricing.add_discount(BulkDiscount::new(2, 10));
//! assert_eq!(pricing.total_cents(&cart, &catalog)?, 8_999);
//!
//! let mut inventory = Inventory::new();
//! inventory.restock(isbn, 5)?;
//!
//! let store = Bookstore::new(catalog, inventory, pricing);
//! assert_eq!(store.place_order(&cart)?, 8_999);
//! assert_eq!(store.stock_of(&isbn), 3);
//! # Ok(())
//! # }
//! ```

mod cart;
mod catalog;
mod discount;
mod inventory;
mod isbn;
mod store;

#[doc(inline)]
pub use cart::{Cart, Line, QuantityError, SubtotalError};
#[doc(inline)]
pub use catalog::{AddError, Book, Catalog};
#[doc(inline)]
pub use discount::{AuthorDiscount, BulkDiscount, Discount, PriceCalculator};
#[doc(inline)]
pub use inventory::{Inventory, Order, RestockError, StockError};
#[doc(inline)]
pub use isbn::{Isbn, IsbnError};
#[doc(inline)]
pub use store::{Bookstore, OrderError};
