//! Stock tracking and checkout.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;

use crate::{Cart, Isbn};

/// Copies in stock per [`Isbn`].
///
/// ISBNs that were never restocked, or whose stock has run out, have a
/// stock of 0. Stock per ISBN never exceeds [`u32::MAX`].
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Inventory, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn, 5);
///
/// let mut cart = Cart::new();
/// cart.add(isbn, 2);
/// let order = inventory.checkout(&cart)?;
/// assert_eq!(order.item_count(), 2);
/// assert_eq!(inventory.stock_of(&isbn), 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    /// Creates an inventory with nothing in stock.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn` to stock.
    ///
    /// # Panics
    ///
    /// Panics if the stock of `isbn` would exceed [`u32::MAX`].
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) {
        if quantity == 0 {
            return;
        }
        let stock = self.stock.entry(isbn).or_insert(0);
        let Some(total) = stock.checked_add(quantity) else {
            panic!(
                "stock overflow: restocking {quantity} copies of {isbn} on top of {stock} exceeds u32::MAX"
            );
        };
        *stock = total;
    }

    /// Returns the number of copies of `isbn` in stock, or 0 if unknown.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes every copy in `cart` from stock and returns the resulting [`Order`].
    ///
    /// Checkout is all-or-nothing: stock is only changed if every ISBN in
    /// the cart has enough copies. The cart itself is not modified. An empty
    /// cart yields an empty order.
    ///
    /// # Errors
    ///
    /// Returns a [`CheckoutError`] if one or more ISBNs lack stock; stock is
    /// left unchanged. [`CheckoutError::shortages`] lists every such ISBN in
    /// cart order, with the quantity requested and the quantity available.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, CheckoutError> {
        let shortages: Vec<Shortage> = cart
            .lines()
            .iter()
            .filter_map(|line| {
                let available = self.stock_of(line.isbn());
                (available < line.quantity()).then(|| Shortage {
                    isbn: *line.isbn(),
                    requested: line.quantity(),
                    available,
                })
            })
            .collect();
        if !shortages.is_empty() {
            return Err(CheckoutError::new(shortages));
        }

        let lines: Vec<OrderLine> = cart
            .lines()
            .iter()
            .map(|line| {
                let isbn = *line.isbn();
                // Validated above: every cart ISBN has at least `quantity` copies.
                if let Entry::Occupied(mut stock) = self.stock.entry(isbn) {
                    *stock.get_mut() -= line.quantity();
                    if *stock.get() == 0 {
                        stock.remove();
                    }
                }
                OrderLine {
                    isbn,
                    quantity: line.quantity(),
                }
            })
            .collect();
        Ok(Order { lines })
    }
}

/// One ISBN in an [`Order`] together with the number of copies bought.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OrderLine {
    isbn: Isbn,
    quantity: u32,
}

impl OrderLine {
    /// Returns the ISBN bought.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies bought; always at least 1.
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// The books bought in a successful [`Inventory::checkout`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Order {
    lines: Vec<OrderLine>,
}

impl Order {
    /// Returns the ISBNs and quantities bought, in the cart's line order.
    #[must_use]
    pub fn lines(&self) -> &[OrderLine] {
        &self.lines
    }

    /// Returns the total number of copies bought.
    #[must_use]
    pub fn item_count(&self) -> u32 {
        // The source cart guarantees the total fits in a u32.
        self.lines.iter().map(OrderLine::quantity).sum()
    }
}

/// An ISBN that did not have enough stock for a checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortage {
    isbn: Isbn,
    requested: u32,
    available: u32,
}

impl Shortage {
    /// Returns the ISBN that was short.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies the cart asked for.
    #[must_use]
    pub fn requested(&self) -> u32 {
        self.requested
    }

    /// Returns the number of copies in stock.
    #[must_use]
    pub fn available(&self) -> u32 {
        self.available
    }
}

/// Error returned when a checkout fails for lack of stock.
///
/// Always holds at least one [`Shortage`].
#[derive(Debug)]
pub struct CheckoutError {
    shortages: Vec<Shortage>,
    backtrace: Backtrace,
}

impl CheckoutError {
    fn new(shortages: Vec<Shortage>) -> Self {
        Self {
            shortages,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns every ISBN that lacked stock, in cart order; never empty.
    #[must_use]
    pub fn shortages(&self) -> &[Shortage] {
        &self.shortages
    }
}

impl fmt::Display for CheckoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not enough stock:")?;
        for (i, s) in self.shortages.iter().enumerate() {
            let sep = if i == 0 { " " } else { "; " };
            write!(
                f,
                "{sep}{} requested {}, available {}",
                s.isbn, s.requested, s.available
            )?;
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for CheckoutError {}
