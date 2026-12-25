//! Stock tracking and checkout.

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt;

use crate::{Cart, Isbn};

/// Stock levels for books, identified by ISBN.
///
/// An inventory is independent of the [`Catalog`](crate::Catalog): it tracks
/// copies on hand, not prices or titles.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Inventory, Isbn};
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 5)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2)?;
///
/// let order = inventory.checkout(&cart)?;
/// assert_eq!(order.item_count(), 2);
/// assert_eq!(inventory.stock_of(&isbn), 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    // Invariant: no entry has a stock of 0.
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    /// Creates an inventory with no stock.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of the book with the given ISBN to stock.
    ///
    /// Restocking a quantity of 0 does nothing.
    ///
    /// # Errors
    ///
    /// Returns a [`StockOverflowError`] if the stock of that ISBN would exceed
    /// [`u32::MAX`]. The inventory is left unchanged in that case.
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) -> Result<(), StockOverflowError> {
        if quantity == 0 {
            return Ok(());
        }
        let current = self.stock_of(&isbn);
        let Some(new_stock) = current.checked_add(quantity) else {
            return Err(StockOverflowError::new(isbn, quantity, current));
        };
        self.stock.insert(isbn, new_stock);
        Ok(())
    }

    /// Returns the number of copies in stock, or 0 for an ISBN that has never
    /// been stocked.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes the cart's copies from stock, all or nothing.
    ///
    /// On success, returns an [`Order`] with one line per cart line, in the
    /// same order as [`Cart::lines`]. An empty cart yields an empty order. The
    /// cart itself is not modified.
    ///
    /// # Errors
    ///
    /// Returns an [`InsufficientStockError`] if any ISBN in the cart has fewer
    /// copies in stock than the cart requests. The error describes the first
    /// such ISBN in cart order. No stock is removed in that case.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Cart, Inventory, Isbn};
    ///
    /// let a = Isbn::parse("9780306406157")?;
    /// let b = Isbn::parse("9783161484100")?;
    /// let mut inventory = Inventory::new();
    /// inventory.restock(a.clone(), 5)?;
    /// inventory.restock(b.clone(), 1)?;
    ///
    /// let mut cart = Cart::new();
    /// cart.add(a.clone(), 2)?;
    /// cart.add(b.clone(), 3)?;
    ///
    /// let err = inventory.checkout(&cart).unwrap_err();
    /// assert_eq!(err.isbn(), &b);
    /// assert_eq!(err.requested(), 3);
    /// assert_eq!(err.available(), 1);
    /// assert_eq!(inventory.stock_of(&a), 5); // nothing was removed
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, InsufficientStockError> {
        // Cart lines have distinct ISBNs, so each can be checked independently.
        for line in cart.lines() {
            let available = self.stock_of(line.isbn());
            if available < line.quantity() {
                return Err(InsufficientStockError::new(
                    line.isbn().clone(),
                    line.quantity(),
                    available,
                ));
            }
        }

        let mut lines = Vec::new();
        for line in cart.lines() {
            let isbn = line.isbn();
            let quantity = line.quantity();
            if let Some(stock) = self.stock.get_mut(isbn) {
                *stock -= quantity;
                if *stock == 0 {
                    self.stock.remove(isbn);
                }
            }
            lines.push(OrderLine {
                isbn: isbn.clone(),
                quantity,
            });
        }
        Ok(Order {
            lines,
            item_count: cart.item_count(),
        })
    }
}

/// One line of an [`Order`]: an ISBN and how many copies were bought.
#[derive(Debug, Clone, PartialEq, Eq)]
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

    /// Returns the number of copies bought. Always at least 1.
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// The result of a successful [`Inventory::checkout`]: the ISBNs and
/// quantities bought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    lines: Vec<OrderLine>,
    item_count: u32,
}

impl Order {
    /// Returns the order's lines, one per distinct ISBN, in the order they
    /// appeared in the cart.
    pub fn lines(&self) -> impl Iterator<Item = &OrderLine> {
        self.lines.iter()
    }

    /// Returns the total number of copies bought.
    #[must_use]
    pub fn item_count(&self) -> u32 {
        self.item_count
    }

    /// Returns `true` if the order contains no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// An error returned by [`Inventory::checkout`] when an ISBN does not have
/// enough copies in stock.
#[derive(Debug)]
pub struct InsufficientStockError {
    isbn: Isbn,
    requested: u32,
    available: u32,
    backtrace: Backtrace,
}

impl InsufficientStockError {
    fn new(isbn: Isbn, requested: u32, available: u32) -> Self {
        Self {
            isbn,
            requested,
            available,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the ISBN that was short.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns how many copies the cart requested.
    #[must_use]
    pub fn requested(&self) -> u32 {
        self.requested
    }

    /// Returns how many copies were in stock. Always less than
    /// [`requested`](Self::requested).
    #[must_use]
    pub fn available(&self) -> u32 {
        self.available
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for InsufficientStockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "not enough stock of ISBN {}: requested {}, available {}",
            self.isbn, self.requested, self.available
        )
    }
}

impl std::error::Error for InsufficientStockError {}

/// An error returned by [`Inventory::restock`] when the stock of an ISBN would
/// exceed [`u32::MAX`].
#[derive(Debug)]
pub struct StockOverflowError {
    isbn: Isbn,
    quantity: u32,
    current: u32,
    backtrace: Backtrace,
}

impl StockOverflowError {
    fn new(isbn: Isbn, quantity: u32, current: u32) -> Self {
        Self {
            isbn,
            quantity,
            current,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the ISBN being restocked.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the quantity that was being added.
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }

    /// Returns the stock before the failed restock.
    #[must_use]
    pub fn current(&self) -> u32 {
        self.current
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for StockOverflowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot restock {} copies of ISBN {}: stock of {} would exceed {}",
            self.quantity,
            self.isbn,
            self.current,
            u32::MAX
        )
    }
}

impl std::error::Error for StockOverflowError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9780000000002";

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, qty) in items {
            cart.add(isbn(text), qty).unwrap();
        }
        cart
    }

    fn inventory(items: &[(&str, u32)]) -> Inventory {
        let mut inventory = Inventory::new();
        for &(text, qty) in items {
            inventory.restock(isbn(text), qty).unwrap();
        }
        inventory
    }

    fn order_lines(order: &Order) -> Vec<(String, u32)> {
        order
            .lines()
            .map(|l| (l.isbn().to_string(), l.quantity()))
            .collect()
    }

    #[test]
    fn unknown_isbn_has_zero_stock() {
        assert_eq!(Inventory::new().stock_of(&isbn(A)), 0);
    }

    #[test]
    fn restock_accumulates() {
        let mut inv = inventory(&[(A, 3)]);
        inv.restock(isbn("978-0-306-40615-7"), 4).unwrap();
        inv.restock(isbn(A), 0).unwrap();
        assert_eq!(inv.stock_of(&isbn(A)), 7);
        assert_eq!(inv.stock_of(&isbn(B)), 0);
    }

    #[test]
    fn restock_overflow_is_rejected_and_stock_unchanged() {
        let mut inv = inventory(&[(A, u32::MAX - 1)]);
        inv.restock(isbn(A), 1).unwrap();
        let err = inv.restock(isbn(A), 1).unwrap_err();
        assert_eq!(err.isbn(), &isbn(A));
        assert_eq!(err.quantity(), 1);
        assert_eq!(err.current(), u32::MAX);
        assert_eq!(inv.stock_of(&isbn(A)), u32::MAX);
    }

    #[test]
    fn checkout_removes_stock_and_returns_order() {
        let mut inv = inventory(&[(A, 5), (B, 2), (C, 9)]);
        let order = inv.checkout(&cart(&[(B, 2), (A, 3)])).unwrap();

        assert_eq!(order_lines(&order), [(B.to_owned(), 2), (A.to_owned(), 3)]);
        assert_eq!(order.item_count(), 5);
        assert!(!order.is_empty());

        assert_eq!(inv.stock_of(&isbn(A)), 2);
        assert_eq!(inv.stock_of(&isbn(B)), 0);
        assert_eq!(inv.stock_of(&isbn(C)), 9);
    }

    #[test]
    fn checkout_can_be_repeated_until_stock_runs_out() {
        let mut inv = inventory(&[(A, 3)]);
        let cart = cart(&[(A, 2)]);
        inv.checkout(&cart).unwrap();
        let err = inv.checkout(&cart).unwrap_err();
        assert_eq!((err.requested(), err.available()), (2, 1));
        assert_eq!(inv.stock_of(&isbn(A)), 1);

        // Sold-out stock can be restocked again.
        inv.restock(isbn(A), 1).unwrap();
        inv.checkout(&cart).unwrap();
        assert_eq!(inv.stock_of(&isbn(A)), 0);
        inv.restock(isbn(A), 4).unwrap();
        assert_eq!(inv.stock_of(&isbn(A)), 4);
    }

    #[test]
    fn checkout_is_all_or_nothing() {
        let mut inv = inventory(&[(A, 5), (B, 1), (C, 5)]);
        let err = inv.checkout(&cart(&[(A, 2), (B, 3), (C, 1)])).unwrap_err();

        assert_eq!(err.isbn(), &isbn(B));
        assert_eq!(err.requested(), 3);
        assert_eq!(err.available(), 1);
        let msg = err.to_string();
        assert!(msg.contains(B) && msg.contains("requested 3") && msg.contains("available 1"));

        assert_eq!(inv.stock_of(&isbn(A)), 5);
        assert_eq!(inv.stock_of(&isbn(B)), 1);
        assert_eq!(inv.stock_of(&isbn(C)), 5);
    }

    #[test]
    fn checkout_reports_never_stocked_isbn() {
        let mut inv = inventory(&[(A, 5)]);
        let err = inv.checkout(&cart(&[(A, 1), (C, 2)])).unwrap_err();
        assert_eq!(err.isbn(), &isbn(C));
        assert_eq!((err.requested(), err.available()), (2, 0));
        assert_eq!(inv.stock_of(&isbn(A)), 5);
    }

    #[test]
    fn checkout_reports_first_short_isbn_in_cart_order() {
        let mut inv = inventory(&[]);
        let err = inv.checkout(&cart(&[(C, 1), (A, 1)])).unwrap_err();
        assert_eq!(err.isbn(), &isbn(C));
    }

    #[test]
    fn checkout_exact_stock_succeeds() {
        let mut inv = inventory(&[(A, 4)]);
        inv.checkout(&cart(&[(A, 4)])).unwrap();
        assert_eq!(inv.stock_of(&isbn(A)), 0);
    }

    #[test]
    fn empty_cart_gives_empty_order() {
        let mut inv = inventory(&[(A, 1)]);
        let order = inv.checkout(&Cart::new()).unwrap();
        assert!(order.is_empty());
        assert_eq!(order.item_count(), 0);
        assert_eq!(inv.stock_of(&isbn(A)), 1);
    }

    #[test]
    fn checkout_does_not_modify_cart() {
        let mut inv = inventory(&[(A, 4)]);
        let cart = cart(&[(A, 2)]);
        inv.checkout(&cart).unwrap();
        assert_eq!(cart.item_count(), 2);
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Inventory>();
        assert_send_sync::<Order>();
        assert_send_sync::<OrderLine>();
        assert_send_sync::<InsufficientStockError>();
        assert_send_sync::<StockOverflowError>();
    }
}
