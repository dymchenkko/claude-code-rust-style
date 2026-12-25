//! Shop inventory tracking.
//!
//! An [`Inventory`] holds the items a shop carries, keyed by SKU. Each
//! [`Item`] records its name, unit price in cents, [`Category`] and the
//! quantity currently in stock. Items are registered with a quantity of zero
//! via [`Inventory::add`], and stock levels then change through
//! [`Inventory::restock`] and [`Inventory::sell`].
//!
//! # Failure behavior
//!
//! Every mutating operation either succeeds completely or returns an
//! [`Error`] and leaves the inventory untouched. Callers can tell failures
//! apart with [`Error::is_duplicate_sku`], [`Error::is_unknown_sku`],
//! [`Error::is_insufficient_stock`] and [`Error::is_overflow`].
//!
//! # Limits
//!
//! Quantities are `u32` and money is `u64` cents. The inventory guarantees
//! that no item's quantity exceeds `u32::MAX` and that the
//! [total stock value](Inventory::total_value_cents) never exceeds
//! `u64::MAX` cents; a restock that would break either limit fails with an
//! overflow error instead of wrapping or saturating.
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
//! assert_eq!(inventory.count_in(Category::Electronics), 1);
//!
//! // Overselling is reported and changes nothing.
//! let err = inventory.sell("TV-55", 5).unwrap_err();
//! assert!(err.is_insufficient_stock());
//! assert_eq!(inventory.quantity_of("TV-55"), Some(3));
//! # Ok(())
//! # }
//! ```

mod category;
mod error;
mod inventory;
mod item;

#[doc(inline)]
pub use category::Category;
#[doc(inline)]
pub use error::Error;
#[doc(inline)]
pub use inventory::{Inventory, Iter};
#[doc(inline)]
pub use item::Item;
