//! Stock levels and checkout.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use crate::{Cart, Isbn};

/// Copies in stock for each ISBN.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Inventory, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 5).unwrap();
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2).unwrap();
///
/// let order = inventory.checkout(&cart).unwrap();
/// assert_eq!(order.item_count(), 2);
/// assert_eq!(inventory.stock_of(&isbn), 3);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    // ISBNs with no stock are not stored.
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    /// Creates an inventory with nothing in stock.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn` to stock. Restocking 0 copies does
    /// nothing.
    ///
    /// # Errors
    ///
    /// Returns [`StockOverflowError`] if the stock of `isbn` would exceed
    /// `u32::MAX`. The inventory is left unchanged in that case.
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) -> Result<(), StockOverflowError> {
        if quantity == 0 {
            return Ok(());
        }
        let current = self.stock_of(&isbn);
        let updated = current
            .checked_add(quantity)
            .ok_or_else(|| StockOverflowError { isbn: isbn.clone() })?;
        self.stock.insert(isbn, updated);
        Ok(())
    }

    /// Returns the number of copies of `isbn` in stock, or 0 if there are
    /// none.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes every copy in `cart` from stock, all or nothing.
    ///
    /// On success, returns an [`Order`] with the same lines as `cart`, in the
    /// same order. An empty cart gives an empty order. The cart itself is not
    /// modified; callers that want to empty it should do so separately.
    ///
    /// # Errors
    ///
    /// Returns [`InsufficientStockError`] if any ISBN in `cart` has fewer
    /// copies in stock than requested. Nothing is removed from stock in that
    /// case. If several ISBNs are short, the first in cart order is reported.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, InsufficientStockError> {
        // Check everything first so that a failure leaves stock untouched.
        // Cart lines have distinct ISBNs, so each check is independent.
        for line in cart.lines() {
            let available = self.stock_of(line.isbn());
            if available < line.quantity() {
                return Err(InsufficientStockError {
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

/// The result of a successful [`Inventory::checkout`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    lines: Vec<OrderLine>,
}

impl Order {
    /// Returns the ISBNs and quantities bought, in cart order.
    pub fn lines(&self) -> &[OrderLine] {
        &self.lines
    }

    /// Returns the total number of copies bought.
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: the order mirrors a cart, whose total fits in u32.
        self.lines.iter().map(|line| line.quantity).sum()
    }
}

/// One ISBN in an [`Order`] together with the number of copies bought.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderLine {
    isbn: Isbn,
    quantity: u32,
}

impl OrderLine {
    /// Returns the line's ISBN.
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies bought. Always at least 1.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// Error returned by [`Inventory::checkout`] when an ISBN is short of stock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InsufficientStockError {
    isbn: Isbn,
    requested: u32,
    available: u32,
}

impl InsufficientStockError {
    /// Returns the ISBN that was short.
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies the cart asked for.
    pub fn requested(&self) -> u32 {
        self.requested
    }

    /// Returns the number of copies in stock.
    pub fn available(&self) -> u32 {
        self.available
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

impl Error for InsufficientStockError {}

/// Error returned by [`Inventory::restock`] when stock would exceed
/// `u32::MAX`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockOverflowError {
    isbn: Isbn,
}

impl StockOverflowError {
    /// Returns the ISBN whose stock would have overflowed.
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }
}

impl fmt::Display for StockOverflowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "stock of ISBN {} would exceed {}", self.isbn, u32::MAX)
    }
}

impl Error for StockOverflowError {}

#[cfg(test)]
mod tests {
    use super::*;

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9783161484100";
    const ISBN_C: &str = "9781861972712";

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

    fn summary(order: &Order) -> Vec<(String, u32)> {
        order
            .lines()
            .iter()
            .map(|line| (line.isbn().to_string(), line.quantity()))
            .collect()
    }

    #[test]
    fn unknown_isbn_has_zero_stock() {
        assert_eq!(Inventory::new().stock_of(&isbn(ISBN_A)), 0);
    }

    #[test]
    fn restock_accumulates() {
        let mut inventory = Inventory::new();
        inventory.restock(isbn(ISBN_A), 3).unwrap();
        inventory.restock(isbn("978-0-306-40615-7"), 4).unwrap();
        inventory.restock(isbn(ISBN_B), 0).unwrap();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 7);
        assert_eq!(inventory.stock_of(&isbn(ISBN_B)), 0);
    }

    #[test]
    fn restock_rejects_overflow_and_leaves_stock_unchanged() {
        let mut inventory = inventory(&[(ISBN_A, u32::MAX)]);
        let err = inventory.restock(isbn(ISBN_A), 1).unwrap_err();
        assert_eq!(err.isbn(), &isbn(ISBN_A));
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), u32::MAX);
    }

    #[test]
    fn checkout_removes_stock_and_returns_order_in_cart_order() {
        let mut inventory = inventory(&[(ISBN_A, 5), (ISBN_B, 2), (ISBN_C, 1)]);
        let order = inventory
            .checkout(&cart(&[(ISBN_B, 2), (ISBN_A, 3)]))
            .unwrap();

        assert_eq!(
            summary(&order),
            [(ISBN_B.to_string(), 2), (ISBN_A.to_string(), 3)]
        );
        assert_eq!(order.item_count(), 5);
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 2);
        assert_eq!(inventory.stock_of(&isbn(ISBN_B)), 0);
        assert_eq!(inventory.stock_of(&isbn(ISBN_C)), 1);
    }

    #[test]
    fn checkout_of_exact_stock_then_restock() {
        let mut inventory = inventory(&[(ISBN_A, 2)]);
        inventory.checkout(&cart(&[(ISBN_A, 2)])).unwrap();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 0);
        inventory.restock(isbn(ISBN_A), 1).unwrap();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 1);
    }

    #[test]
    fn checkout_failure_reports_shortage_and_removes_nothing() {
        let mut inventory = inventory(&[(ISBN_A, 5), (ISBN_B, 1)]);
        let before = inventory.clone();

        // A is fine and comes first; B is short.
        let err = inventory
            .checkout(&cart(&[(ISBN_A, 3), (ISBN_B, 2)]))
            .unwrap_err();
        assert_eq!(err.isbn(), &isbn(ISBN_B));
        assert_eq!(err.requested(), 2);
        assert_eq!(err.available(), 1);
        assert_eq!(
            err.to_string(),
            format!("not enough stock of ISBN {ISBN_B}: requested 2, available 1")
        );
        assert_eq!(inventory, before);
    }

    #[test]
    fn checkout_reports_isbn_never_stocked() {
        let mut inventory = inventory(&[(ISBN_A, 5)]);
        let err = inventory.checkout(&cart(&[(ISBN_C, 1)])).unwrap_err();
        assert_eq!(err.isbn(), &isbn(ISBN_C));
        assert_eq!(err.available(), 0);
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 5);
    }

    #[test]
    fn checkout_reports_first_short_isbn_in_cart_order() {
        let mut inventory = Inventory::new();
        let err = inventory
            .checkout(&cart(&[(ISBN_C, 1), (ISBN_A, 1)]))
            .unwrap_err();
        assert_eq!(err.isbn(), &isbn(ISBN_C));
    }

    #[test]
    fn checkout_of_empty_cart_gives_empty_order() {
        let mut inventory = inventory(&[(ISBN_A, 1)]);
        let order = inventory.checkout(&Cart::new()).unwrap();
        assert!(order.lines().is_empty());
        assert_eq!(order.item_count(), 0);
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 1);
    }

    #[test]
    fn checkout_does_not_modify_cart() {
        let mut inventory = inventory(&[(ISBN_A, 5)]);
        let cart = cart(&[(ISBN_A, 2)]);
        inventory.checkout(&cart).unwrap();
        assert_eq!(cart.item_count(), 2);
    }
}
