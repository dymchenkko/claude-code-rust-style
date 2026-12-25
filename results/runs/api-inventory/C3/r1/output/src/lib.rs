//! Tracks a shop's inventory: registered items, their stock levels, and stock value.
//!
//! The central type is [`Inventory`], a collection of [`Item`]s keyed by their SKU
//! (stock keeping unit). Items are registered once with [`Inventory::add`], start out
//! with a quantity of zero, and are then moved in and out of stock with
//! [`Inventory::restock`] and [`Inventory::sell`].
//!
//! Every mutating operation either succeeds completely or fails with an [`Error`] and
//! leaves the inventory untouched. Callers can inspect the error via methods such as
//! [`Error::is_unknown_sku`] to decide how to react.
//!
//! # Examples
//!
//! ```
//! use stockroom::{Category, Inventory};
//!
//! # fn main() -> Result<(), stockroom::Error> {
//! let mut inventory = Inventory::new();
//! inventory.add("TV-55", "55\" Television", 49_999, Category::Electronics)?;
//! inventory.add("APL-1", "Apple", 45, Category::Grocery)?;
//!
//! inventory.restock("TV-55", 3)?;
//! inventory.restock("APL-1", 200)?;
//! inventory.sell("APL-1", 20)?;
//!
//! assert_eq!(inventory.quantity_of("APL-1"), Some(180));
//! assert_eq!(inventory.total_value_cents(), 3 * 49_999 + 180 * 45);
//! assert_eq!(inventory.count_in(Category::Grocery), 1);
//!
//! // Selling more than is in stock fails and changes nothing.
//! let err = inventory.sell("TV-55", 4).unwrap_err();
//! assert!(err.is_insufficient_stock());
//! assert_eq!(inventory.quantity_of("TV-55"), Some(3));
//! # Ok(())
//! # }
//! ```
//!
//! # Value limits
//!
//! Quantities are `u32` and prices are `u64` cents. The inventory guarantees that the
//! total stock value always fits in a `u64`: a restock that would overflow either an
//! item's quantity or the total value is rejected with an error (see
//! [`Error::is_overflow`]). This keeps [`Inventory::total_value_cents`] infallible.

mod category;
mod error;
mod inventory;
mod item;

#[doc(inline)]
pub use category::Category;
#[doc(inline)]
pub use error::Error;
#[doc(inline)]
pub use inventory::Inventory;
#[doc(inline)]
pub use item::Item;
