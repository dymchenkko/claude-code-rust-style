//! An online bookstore library.

pub mod bookstore;
pub mod cart;
pub mod catalog;
pub mod discount;
pub mod inventory;
pub mod isbn;

pub use bookstore::{Bookstore, PlaceOrderError};
pub use cart::{AddToCartError, Cart, CartLine, SubtotalError};
pub use catalog::{AddBookError, Book, Catalog};
pub use discount::{AuthorDiscount, BulkDiscount, Discount, InvalidPercentError, PriceCalculator};
pub use inventory::{CheckoutError, Inventory, Order, OrderLine, RestockError};
pub use isbn::{Isbn, ParseIsbnError};
