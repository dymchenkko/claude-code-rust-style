//! Shop inventory tracking.
//!
//! `stockroom` keeps track of the items a shop sells: their SKU, name, price,
//! category and how many units are currently in stock. It is intended as the
//! shared foundation for point-of-sale and reporting tools.
//!
//! The central type is [`Inventory`]. Items are registered with
//! [`Inventory::add`], stock moves in with [`Inventory::restock`] and out with
//! [`Inventory::sell`]. Every fallible operation returns an
//! [`InventoryError`] and leaves the inventory unchanged on failure.
//!
//! # Example
//!
//! ```
//! use stockroom::{Category, Inventory};
//!
//! # fn main() -> Result<(), stockroom::InventoryError> {
//! let mut inventory = Inventory::new();
//! inventory.add("TV-55", "55\" Television", 49_999, Category::Electronics)?;
//! inventory.restock("TV-55", 4)?;
//! inventory.sell("TV-55", 1)?;
//!
//! assert_eq!(inventory.quantity_of("TV-55"), Some(3));
//! assert_eq!(inventory.total_value_cents(), 3 * 49_999);
//! assert_eq!(inventory.count_in(Category::Electronics), 1);
//!
//! // Failures are reported, and nothing changes.
//! let err = inventory.sell("TV-55", 10).unwrap_err();
//! assert!(err.is_insufficient_stock());
//! assert_eq!(inventory.quantity_of("TV-55"), Some(3));
//! # Ok(())
//! # }
//! ```
//!
//! # Monetary values
//!
//! Prices and totals are whole cents stored as `u64`, so no rounding ever
//! occurs. The inventory guarantees that [`Inventory::total_value_cents`]
//! always fits in a `u64`: a restock that would push the total past
//! `u64::MAX` is rejected instead.

mod category;
mod error;
mod inventory;
mod item;

pub use category::Category;
pub use error::InventoryError;
pub use inventory::Inventory;
pub use item::Item;
