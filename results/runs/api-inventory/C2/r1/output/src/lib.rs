//! Shop inventory tracking.
//!
//! `stockroom` keeps track of the items a shop stocks: their SKU, name, unit
//! price, category and how many units are on hand. It is intended as a
//! building block for point-of-sale and reporting tools.
//!
//! # Examples
//!
//! ```
//! use stockroom::{Category, Inventory};
//!
//! # fn main() -> Result<(), stockroom::InventoryError> {
//! let mut inventory = Inventory::new();
//! inventory.add("TV-55", "55\" Television", 49_999, Category::Electronics)?;
//! inventory.restock("TV-55", 3)?;
//! inventory.sell("TV-55", 1)?;
//!
//! assert_eq!(inventory.quantity_of("TV-55"), Some(2));
//! assert_eq!(inventory.total_value_cents(), 99_998);
//! assert_eq!(inventory.count_in(Category::Electronics), 1);
//!
//! // Failures are reported, and leave the inventory untouched.
//! let err = inventory.sell("TV-55", 5).unwrap_err();
//! assert!(err.is_insufficient_stock());
//! assert_eq!(inventory.quantity_of("TV-55"), Some(2));
//! # Ok(())
//! # }
//! ```
//!
//! # Invariants
//!
//! Every operation either succeeds completely or fails without modifying the
//! inventory. Operations that would overflow an item's quantity (`u32`) or the
//! inventory's total value (`u64` cents) are rejected, so
//! [`Inventory::total_value_cents`] is always exact.

mod category;
mod error;
mod inventory;
mod item;

pub use category::Category;
pub use error::InventoryError;
pub use inventory::{Inventory, Iter};
pub use item::Item;
