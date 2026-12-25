//! Stock tracking and checkout.

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt::{self, Display, Formatter};

use crate::error::write_backtrace;
use crate::{Cart, Isbn, Order};

/// The number of copies in stock for each ISBN.
///
/// Inventory is independent of the [`Catalog`](crate::Catalog): stock can be
/// held for any ISBN, and checkout does not consult the catalog.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Inventory, Isbn};
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn, 5)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn, 2)?;
///
/// let order = inventory.checkout(&cart)?;
/// assert_eq!(order.quantity(&isbn), 2);
/// assert_eq!(inventory.stock_of(&isbn), 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    /// Copies in stock; ISBNs with no stock have no entry.
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    /// Creates an inventory with no stock.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn` to stock.
    ///
    /// Restocking a quantity of zero does nothing.
    ///
    /// # Errors
    ///
    /// Returns a [`RestockError`] if the stock of `isbn` would exceed
    /// [`u32::MAX`]. The inventory is left unchanged in that case.
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) -> Result<(), RestockError> {
        if quantity == 0 {
            return Ok(());
        }
        let current = self.stock_of(&isbn);
        let Some(updated) = current.checked_add(quantity) else {
            return Err(RestockError {
                isbn,
                requested: quantity,
                stock: current,
                backtrace: Backtrace::capture(),
            });
        };
        self.stock.insert(isbn, updated);
        Ok(())
    }

    /// Returns the number of copies of `isbn` in stock, or 0 if none.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes the cart's copies from stock and returns the resulting [`Order`].
    ///
    /// Checkout is all-or-nothing: stock is first checked for every line of
    /// the cart, and only if all are available is any stock removed. The
    /// cart itself is not modified; callers typically discard or clear it
    /// after a successful checkout. Checking out an empty cart succeeds with
    /// an empty order.
    ///
    /// # Errors
    ///
    /// Returns a [`StockError`] if some ISBN in the cart has fewer copies in
    /// stock than requested. It names the first such ISBN in cart order,
    /// with the requested and available quantities. The inventory is left
    /// unchanged in that case.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, StockError> {
        if let Some((isbn, requested)) = cart
            .lines()
            .find(|&(isbn, requested)| self.stock_of(isbn) < requested)
        {
            return Err(StockError {
                isbn: *isbn,
                requested,
                available: self.stock_of(isbn),
                backtrace: Backtrace::capture(),
            });
        }

        let mut lines = Vec::with_capacity(cart.lines().len());
        for (isbn, quantity) in cart.lines() {
            let remaining = self.stock_of(isbn) - quantity;
            if remaining == 0 {
                self.stock.remove(isbn);
            } else {
                self.stock.insert(*isbn, remaining);
            }
            lines.push((*isbn, quantity));
        }
        Ok(Order::new(lines, cart.item_count()))
    }
}

/// An error returned when checkout fails because an ISBN is short of stock.
#[derive(Debug)]
pub struct StockError {
    isbn: Isbn,
    requested: u32,
    available: u32,
    backtrace: Backtrace,
}

impl StockError {
    /// Returns the ISBN that is short of stock.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies the cart requested.
    #[must_use]
    pub fn requested(&self) -> u32 {
        self.requested
    }

    /// Returns the number of copies in stock, which is less than requested.
    #[must_use]
    pub fn available(&self) -> u32 {
        self.available
    }
}

impl Display for StockError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "not enough stock for ISBN {}: requested {}, available {}",
            self.isbn, self.requested, self.available
        )?;
        write_backtrace(f, &self.backtrace)
    }
}

impl std::error::Error for StockError {}

/// An error returned when restocking would exceed the maximum stock of [`u32::MAX`].
#[derive(Debug)]
pub struct RestockError {
    isbn: Isbn,
    requested: u32,
    stock: u32,
    backtrace: Backtrace,
}

impl RestockError {
    /// Returns the ISBN that could not be restocked.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies that were to be added.
    #[must_use]
    pub fn requested(&self) -> u32 {
        self.requested
    }

    /// Returns the number of copies already in stock.
    #[must_use]
    pub fn stock(&self) -> u32 {
        self.stock
    }
}

impl Display for RestockError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "adding {} copies of ISBN {} to the {} in stock would exceed the maximum of {}",
            self.requested,
            self.isbn,
            self.stock,
            u32::MAX
        )?;
        write_backtrace(f, &self.backtrace)
    }
}

impl std::error::Error for RestockError {}
