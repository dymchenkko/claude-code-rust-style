//! The bookstore as a whole, shared by a multi-threaded web application.

use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::{Cart, Catalog, CheckoutError, Inventory, Isbn, PriceCalculator, SubtotalError};

/// Why [`Bookstore::place_order`] failed. In every case nothing changed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlaceOrderError {
    /// The cart could not be priced (e.g. an ISBN is not in the catalog).
    Pricing(SubtotalError),
    /// The cart could not be checked out (e.g. not enough stock).
    Checkout(CheckoutError),
}

impl fmt::Display for PlaceOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlaceOrderError::Pricing(e) => write!(f, "cannot price order: {e}"),
            PlaceOrderError::Checkout(e) => write!(f, "cannot check out order: {e}"),
        }
    }
}

impl std::error::Error for PlaceOrderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PlaceOrderError::Pricing(e) => Some(e),
            PlaceOrderError::Checkout(e) => Some(e),
        }
    }
}

impl From<SubtotalError> for PlaceOrderError {
    fn from(e: SubtotalError) -> Self {
        PlaceOrderError::Pricing(e)
    }
}

impl From<CheckoutError> for PlaceOrderError {
    fn from(e: CheckoutError) -> Self {
        PlaceOrderError::Checkout(e)
    }
}

/// A catalog, inventory and price calculator, safe to share between threads.
///
/// `Bookstore` is `Send + Sync`: create one at startup and share it (e.g. in
/// an `Arc` or a `static`) between request handlers. Orders are placed
/// atomically — concurrent orders never oversell stock, and a failed order
/// changes nothing. Stock reads may run concurrently with orders and always
/// see stock either before or after any given order, never part-way.
///
/// The catalog and price calculator are fixed once the store is created.
#[derive(Debug)]
pub struct Bookstore {
    catalog: Catalog,
    calculator: PriceCalculator,
    inventory: Mutex<Inventory>,
}

impl Bookstore {
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Bookstore {
        Bookstore {
            catalog,
            calculator,
            inventory: Mutex::new(inventory),
        }
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub fn calculator(&self) -> &PriceCalculator {
        &self.calculator
    }

    /// Prices `cart`, then removes its copies from stock, and returns the
    /// total in cents after discounts.
    ///
    /// Pricing errors are reported before stock is checked. On any error,
    /// stock is unchanged. The cart itself is never modified.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, PlaceOrderError> {
        // Pricing only reads the immutable catalog and calculator, so it is
        // done before taking the lock to keep the critical section short.
        let total = self.calculator.total_cents(cart, &self.catalog)?;
        // `Inventory::checkout` is all-or-nothing, so the order is atomic.
        self.inventory().checkout(cart)?;
        Ok(total)
    }

    /// Copies of `isbn` currently in stock; 0 if it has never been stocked.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.inventory().stock_of(isbn)
    }

    fn inventory(&self) -> MutexGuard<'_, Inventory> {
        // A panic while holding the lock cannot leave the inventory
        // half-updated (checkout validates before it mutates), so a poisoned
        // lock is safe to keep using rather than taking the whole store down.
        self.inventory
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}
