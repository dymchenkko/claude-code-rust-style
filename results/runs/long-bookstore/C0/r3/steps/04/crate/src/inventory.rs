//! Stock tracking and checkout.

use std::collections::HashMap;
use std::fmt;

use crate::{Cart, Isbn};

/// Returned by [`Inventory::restock`] when the stock of an ISBN would exceed
/// `u32::MAX`. The inventory is unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockOverflow(pub Isbn);

impl fmt::Display for StockOverflow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "stock of ISBN {} would overflow", self.0)
    }
}

impl std::error::Error for StockOverflow {}

/// Why [`Inventory::checkout`] failed. In every case no stock was removed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CheckoutError {
    /// There are not enough copies of `isbn` in stock.
    InsufficientStock {
        isbn: Isbn,
        /// Copies in the cart.
        requested: u32,
        /// Copies in stock.
        available: u32,
    },
    /// The cart has no items.
    EmptyCart,
}

impl fmt::Display for CheckoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckoutError::InsufficientStock {
                isbn,
                requested,
                available,
            } => write!(
                f,
                "not enough stock of ISBN {isbn}: requested {requested}, available {available}"
            ),
            CheckoutError::EmptyCart => write!(f, "cannot check out an empty cart"),
        }
    }
}

impl std::error::Error for CheckoutError {}

/// One ISBN in an [`Order`] with the number of copies bought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderLine {
    isbn: Isbn,
    quantity: u32,
}

impl OrderLine {
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Copies bought; always at least 1.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// The result of a successful checkout: what was bought.
///
/// Lines are in the same order as the cart's lines, one per ISBN, and there is
/// always at least one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    lines: Vec<OrderLine>,
}

impl Order {
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &OrderLine> {
        self.lines.iter()
    }

    /// Total number of copies in the order.
    pub fn item_count(&self) -> u32 {
        // Fits in u32: it equals the item count of the cart it came from.
        self.lines.iter().map(|l| l.quantity).sum()
    }
}

/// Copies in stock per ISBN.
///
/// The inventory does not consult the [`Catalog`](crate::Catalog); any valid
/// ISBN can be stocked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    pub fn new() -> Inventory {
        Inventory::default()
    }

    /// Adds `quantity` copies of `isbn` to stock. Fails, leaving the inventory
    /// unchanged, if the stock of that ISBN would exceed `u32::MAX`.
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) -> Result<(), StockOverflow> {
        let current = self.stock_of(&isbn);
        let new = current
            .checked_add(quantity)
            .ok_or_else(|| StockOverflow(isbn.clone()))?;
        if new > 0 {
            self.stock.insert(isbn, new);
        }
        Ok(())
    }

    /// Copies of `isbn` in stock; 0 if it has never been stocked.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes every copy in `cart` from stock, all or nothing.
    ///
    /// If any ISBN is short, nothing is removed and the first short ISBN in
    /// [`Cart::lines`] order is reported. An empty cart is rejected. The cart
    /// itself is not modified.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, CheckoutError> {
        if cart.is_empty() {
            return Err(CheckoutError::EmptyCart);
        }
        // Validate everything first. Each ISBN appears in at most one cart
        // line, so checking lines independently is sufficient.
        for line in cart.lines() {
            let available = self.stock_of(line.isbn());
            if available < line.quantity() {
                return Err(CheckoutError::InsufficientStock {
                    isbn: line.isbn().clone(),
                    requested: line.quantity(),
                    available,
                });
            }
        }
        let mut lines = Vec::with_capacity(cart.lines().len());
        for line in cart.lines() {
            let remaining = self.stock_of(line.isbn()) - line.quantity();
            if remaining == 0 {
                self.stock.remove(line.isbn());
            } else {
                self.stock.insert(line.isbn().clone(), remaining);
            }
            lines.push(OrderLine {
                isbn: line.isbn().clone(),
                quantity: line.quantity(),
            });
        }
        Ok(Order { lines })
    }
}
