//! Stock levels and checkout.

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt;

use crate::{Cart, Isbn};

/// How many copies of each book are in stock.
///
/// Stock is tracked by ISBN only and is independent of the
/// [`Catalog`](crate::Catalog): a book can be in stock without being listed,
/// and vice versa.
///
/// # Example
///
/// ```
/// use bookshop::{Cart, Inventory, Isbn};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 5)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2)?;
///
/// let order = inventory.checkout(&cart)?;
/// assert_eq!(order.item_count(), 2);
/// assert_eq!(inventory.stock_of(&isbn), 3);
/// # Ok(())
/// # }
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

    /// Adds `quantity` copies of a book to stock.
    ///
    /// Restocking a quantity of 0 does nothing.
    ///
    /// # Errors
    ///
    /// Returns a [`RestockOverflowError`] if the book's stock would exceed
    /// [`u32::MAX`]. The stock is left unchanged.
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) -> Result<(), RestockOverflowError> {
        if quantity == 0 {
            return Ok(());
        }
        let current = self.stock_of(&isbn);
        let Some(new) = current.checked_add(quantity) else {
            return Err(RestockOverflowError::new(isbn, quantity, current));
        };
        self.stock.insert(isbn, new);
        Ok(())
    }

    /// Returns how many copies of a book are in stock. 0 for unknown ISBNs.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes a cart's copies from stock and returns the resulting order.
    ///
    /// Either every line of the cart is taken from stock, or nothing is. The
    /// cart itself is not modified. An empty cart produces an empty order.
    ///
    /// # Errors
    ///
    /// Returns an [`OutOfStockError`] if any ISBN in the cart has less stock
    /// than requested. [`OutOfStockError::shortages`] lists every such ISBN,
    /// in cart order, with the quantities requested and available. Stock is
    /// left unchanged.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, OutOfStockError> {
        // A cart has at most one line per ISBN, so each line can be checked
        // against stock independently.
        let shortages: Vec<Shortage> = cart
            .lines()
            .filter_map(|line| {
                let available = self.stock_of(line.isbn());
                (available < line.quantity()).then(|| Shortage {
                    isbn: line.isbn().clone(),
                    requested: line.quantity(),
                    available,
                })
            })
            .collect();
        if !shortages.is_empty() {
            return Err(OutOfStockError::new(shortages));
        }

        let lines: Vec<OrderLine> = cart
            .lines()
            .map(|line| OrderLine {
                isbn: line.isbn().clone(),
                quantity: line.quantity(),
            })
            .collect();
        for line in &lines {
            if let Some(stock) = self.stock.get_mut(&line.isbn) {
                // Checked above: stock >= quantity.
                *stock -= line.quantity;
            }
        }
        Ok(Order {
            item_count: cart.item_count(),
            lines,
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
    pub const fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies bought. Always at least 1.
    #[must_use]
    pub const fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// The books bought in a successful [`Inventory::checkout`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    lines: Vec<OrderLine>,
    item_count: u32,
}

impl Order {
    /// Returns the order's lines, in the same order as the cart's lines.
    #[must_use]
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &OrderLine> + '_ {
        self.lines.iter()
    }

    /// Returns the total number of copies bought.
    #[must_use]
    pub const fn item_count(&self) -> u32 {
        self.item_count
    }

    /// Returns `true` if nothing was bought.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// An ISBN that did not have enough stock for a checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortage {
    isbn: Isbn,
    requested: u32,
    available: u32,
}

impl Shortage {
    /// Returns the ISBN that was short.
    #[must_use]
    pub const fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns how many copies the cart asked for.
    #[must_use]
    pub const fn requested(&self) -> u32 {
        self.requested
    }

    /// Returns how many copies were in stock. Always less than [`requested`](Self::requested).
    #[must_use]
    pub const fn available(&self) -> u32 {
        self.available
    }
}

impl fmt::Display for Shortage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (requested {}, available {})",
            self.isbn, self.requested, self.available
        )
    }
}

/// A checkout failed because some books did not have enough stock.
#[derive(Debug)]
pub struct OutOfStockError {
    /// Non-empty, in cart order.
    shortages: Vec<Shortage>,
    backtrace: Backtrace,
}

impl OutOfStockError {
    fn new(shortages: Vec<Shortage>) -> Self {
        Self {
            shortages,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns every ISBN that was short, in cart order. Never empty.
    #[must_use]
    pub fn shortages(&self) -> &[Shortage] {
        &self.shortages
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub const fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for OutOfStockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not enough stock: ")?;
        for (i, shortage) in self.shortages.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{shortage}")?;
        }
        Ok(())
    }
}

impl std::error::Error for OutOfStockError {}

/// Copies could not be restocked because the book's stock would exceed [`u32::MAX`].
#[derive(Debug)]
pub struct RestockOverflowError {
    isbn: Isbn,
    quantity: u32,
    current: u32,
    backtrace: Backtrace,
}

impl RestockOverflowError {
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
    pub const fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the quantity that could not be added.
    #[must_use]
    pub const fn quantity(&self) -> u32 {
        self.quantity
    }

    /// Returns the stock level at the time, which was left unchanged.
    #[must_use]
    pub const fn current_stock(&self) -> u32 {
        self.current
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub const fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for RestockOverflowError {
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

impl std::error::Error for RestockOverflowError {}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9780000000002";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in items {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    fn inventory(items: &[(&str, u32)]) -> Inventory {
        let mut inventory = Inventory::new();
        for &(text, quantity) in items {
            inventory.restock(isbn(text), quantity).unwrap();
        }
        inventory
    }

    fn stock(inventory: &Inventory) -> [u32; 3] {
        [A, B, C].map(|text| inventory.stock_of(&isbn(text)))
    }

    fn order_lines(order: &Order) -> Vec<(String, u32)> {
        order
            .lines()
            .map(|line| (line.isbn().to_string(), line.quantity()))
            .collect()
    }

    #[test]
    fn new_inventory_has_no_stock() {
        let inventory = Inventory::new();
        assert_eq!(stock(&inventory), [0, 0, 0]);
    }

    #[test]
    fn restock_accumulates() {
        let mut inventory = Inventory::new();
        inventory.restock(isbn(A), 3).unwrap();
        inventory.restock(isbn("978-0-306-40615-7"), 4).unwrap();
        inventory.restock(isbn(B), 0).unwrap();
        assert_eq!(stock(&inventory), [7, 0, 0]);
    }

    #[test]
    fn restock_overflow_is_rejected_and_stock_unchanged() {
        let mut inventory = inventory(&[(A, u32::MAX - 1)]);
        let err = inventory.restock(isbn(A), 2).unwrap_err();
        assert_eq!(err.isbn(), &isbn(A));
        assert_eq!(err.quantity(), 2);
        assert_eq!(err.current_stock(), u32::MAX - 1);
        assert_eq!(
            err.to_string(),
            format!(
                "cannot restock 2 copies of ISBN {A}: stock of {} would exceed {}",
                u32::MAX - 1,
                u32::MAX
            )
        );
        assert_eq!(inventory.stock_of(&isbn(A)), u32::MAX - 1);

        inventory.restock(isbn(A), 1).unwrap();
        assert_eq!(inventory.stock_of(&isbn(A)), u32::MAX);
    }

    #[test]
    fn checkout_removes_stock_and_returns_order() {
        let mut inventory = inventory(&[(A, 5), (B, 2), (C, 1)]);
        let cart = cart(&[(B, 2), (A, 3)]);

        let order = inventory.checkout(&cart).unwrap();
        assert_eq!(order_lines(&order), [(B.to_owned(), 2), (A.to_owned(), 3)]);
        assert_eq!(order.item_count(), 5);
        assert!(!order.is_empty());
        assert_eq!(stock(&inventory), [2, 0, 1]);

        // The cart is untouched.
        assert_eq!(cart.item_count(), 5);
    }

    #[test]
    fn checkout_of_empty_cart_returns_empty_order() {
        let mut inventory = inventory(&[(A, 1)]);
        let order = inventory.checkout(&Cart::new()).unwrap();
        assert!(order.is_empty());
        assert_eq!(order.item_count(), 0);
        assert_eq!(order.lines().len(), 0);
        assert_eq!(stock(&inventory), [1, 0, 0]);
    }

    #[test]
    fn checkout_with_exact_stock_succeeds() {
        let mut inventory = inventory(&[(A, 2)]);
        inventory.checkout(&cart(&[(A, 2)])).unwrap();
        assert_eq!(inventory.stock_of(&isbn(A)), 0);
        // Now empty: a further checkout fails.
        let err = inventory.checkout(&cart(&[(A, 1)])).unwrap_err();
        assert_eq!(err.shortages()[0].available(), 0);
    }

    #[test]
    fn short_stock_removes_nothing_and_reports_details() {
        let mut inventory = inventory(&[(A, 5), (B, 1)]);
        // A is fine, B is short, C was never stocked.
        let cart = cart(&[(A, 3), (B, 2), (C, 4)]);

        let err = inventory.checkout(&cart).unwrap_err();
        let shortages: Vec<(String, u32, u32)> = err
            .shortages()
            .iter()
            .map(|s| (s.isbn().to_string(), s.requested(), s.available()))
            .collect();
        assert_eq!(shortages, [(B.to_owned(), 2, 1), (C.to_owned(), 4, 0)]);
        assert_eq!(
            err.to_string(),
            format!(
                "not enough stock: {B} (requested 2, available 1), \
                 {C} (requested 4, available 0)"
            )
        );

        // Nothing was removed, including the line that had enough stock.
        assert_eq!(stock(&inventory), [5, 1, 0]);
    }

    #[test]
    fn checkout_succeeds_after_restocking_shortfall() {
        let mut inventory = inventory(&[(A, 1)]);
        let cart = cart(&[(A, 3)]);
        assert!(inventory.checkout(&cart).is_err());
        inventory.restock(isbn(A), 2).unwrap();
        assert_eq!(inventory.checkout(&cart).unwrap().item_count(), 3);
        assert_eq!(inventory.stock_of(&isbn(A)), 0);
    }

    #[test]
    fn types_are_send_and_sync() {
        const fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Inventory>();
        assert_send_sync::<Order>();
        assert_send_sync::<OrderLine>();
        assert_send_sync::<Shortage>();
        assert_send_sync::<OutOfStockError>();
        assert_send_sync::<RestockOverflowError>();
    }
}
