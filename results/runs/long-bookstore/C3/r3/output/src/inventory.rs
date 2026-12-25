//! Stock levels per ISBN, and checking out carts against them.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::BTreeMap;
use std::fmt;

use crate::{Cart, Isbn, Line};

/// The number of copies in stock for each ISBN.
///
/// ISBNs that were never restocked, or whose stock has run out, have a stock
/// of 0. The inventory is independent of any [`Catalog`](crate::Catalog).
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Inventory, Isbn};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn, 2)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn, 3)?;
/// let err = inventory.checkout(&cart).unwrap_err();
/// assert_eq!((err.requested(), err.available()), (3, 2));
/// assert_eq!(inventory.stock_of(&isbn), 2);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    // Only ISBNs with a non-zero stock are stored.
    stock: BTreeMap<Isbn, u32>,
}

impl Inventory {
    /// Creates an inventory with nothing in stock.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn` to stock.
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
        let new = current
            .checked_add(quantity)
            .ok_or_else(|| RestockError::new(isbn, quantity, current))?;
        self.stock.insert(isbn, new);
        Ok(())
    }

    /// Returns the number of copies of `isbn` in stock, or 0 if there are none.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes all of `cart`'s copies from stock and returns the resulting order.
    ///
    /// Either every line of the cart is taken from stock, or, on error, nothing
    /// is. The returned [`Order`] lists the same ISBNs and quantities as the
    /// cart, in the same order. Checking out an empty cart returns an empty
    /// order. The cart itself is not modified.
    ///
    /// # Errors
    ///
    /// Returns a [`StockError`] if any ISBN in the cart has fewer copies in
    /// stock than requested. If several are short, the first in cart order is
    /// reported.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, StockError> {
        // Validate everything before mutating, so failure leaves stock intact.
        // Cart lines have distinct ISBNs, so each line can be checked alone.
        for line in cart.lines() {
            let available = self.stock_of(line.isbn());
            if available < line.quantity() {
                return Err(StockError::new(*line.isbn(), line.quantity(), available));
            }
        }
        for line in cart.lines() {
            if let Some(stock) = self.stock.get_mut(line.isbn()) {
                *stock -= line.quantity();
                if *stock == 0 {
                    self.stock.remove(line.isbn());
                }
            }
        }
        Ok(Order {
            lines: cart.lines().copied().collect(),
        })
    }
}

/// The ISBNs and quantities bought in a successful [`Inventory::checkout`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Order {
    lines: Vec<Line>,
}

impl Order {
    /// Returns the order's lines, in the order they appeared in the cart.
    #[must_use]
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &Line> + DoubleEndedIterator {
        self.lines.iter()
    }

    /// Returns the total number of copies bought.
    #[must_use]
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: the lines come from a `Cart`, whose total fits `u32`.
        self.lines.iter().map(Line::quantity).sum()
    }

    /// Returns `true` if the order contains no lines.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// The error returned when checkout fails because a book is out of stock.
///
/// Reports which ISBN was short, how many copies the cart requested and how
/// many were in stock.
#[derive(Debug)]
pub struct StockError {
    isbn: Isbn,
    requested: u32,
    available: u32,
    backtrace: Backtrace,
}

impl StockError {
    fn new(isbn: Isbn, requested: u32, available: u32) -> Self {
        Self {
            isbn,
            requested,
            available,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the ISBN that did not have enough stock.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns how many copies of [`isbn`](Self::isbn) the cart requested.
    #[must_use]
    pub fn requested(&self) -> u32 {
        self.requested
    }

    /// Returns how many copies of [`isbn`](Self::isbn) were in stock.
    #[must_use]
    pub fn available(&self) -> u32 {
        self.available
    }
}

impl fmt::Display for StockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "not enough stock of {}: requested {}, available {}",
            self.isbn, self.requested, self.available
        )?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for StockError {}

/// The error returned when restocking would exceed the maximum stock.
///
/// The stock of a single ISBN is at most [`u32::MAX`].
#[derive(Debug)]
pub struct RestockError {
    isbn: Isbn,
    quantity: u32,
    current: u32,
    backtrace: Backtrace,
}

impl RestockError {
    fn new(isbn: Isbn, quantity: u32, current: u32) -> Self {
        Self {
            isbn,
            quantity,
            current,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the ISBN that could not be restocked.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the quantity that could not be added.
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }

    /// Returns the stock of [`isbn`](Self::isbn) before the failed restock.
    #[must_use]
    pub fn current(&self) -> u32 {
        self.current
    }
}

impl fmt::Display for RestockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot restock {} copies of {}: stock of {} would exceed {}",
            self.quantity,
            self.isbn,
            self.current,
            u32::MAX
        )?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for RestockError {}
