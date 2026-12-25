//! An online bookstore library.

pub mod bookstore;
pub mod cart;
pub mod catalog;
pub mod discount;
pub mod inventory;
pub mod isbn;

pub use bookstore::{Bookstore, OrderError};
pub use cart::{Cart, CartError, CartLine};
pub use catalog::{Book, Catalog, CatalogError};
pub use discount::{AuthorDiscount, BulkDiscount, Discount, DiscountError, PriceCalculator};
pub use inventory::{Inventory, InventoryError, Order, OrderLine};
pub use isbn::{Isbn, IsbnError};
