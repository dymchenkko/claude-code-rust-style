//! Stock levels and checkout.

use std::collections::HashMap;
use std::fmt;

use crate::cart::Cart;
use crate::isbn::Isbn;

/// One ISBN in an order, with the number of copies bought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderLine {
    isbn: Isbn,
    quantity: u32,
}

impl OrderLine {
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Number of copies bought; always at least 1.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// The result of a successful checkout: what was bought, in cart order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    lines: Vec<OrderLine>,
}

impl Order {
    /// The ISBNs and quantities bought, in the order they appear in the cart.
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &OrderLine> + DoubleEndedIterator + '_ {
        self.lines.iter()
    }

    /// Copies of `isbn` in this order; 0 if it isn't in the order.
    pub fn quantity_of(&self, isbn: &Isbn) -> u32 {
        self.lines
            .iter()
            .find(|line| &line.isbn == isbn)
            .map_or(0, |line| line.quantity)
    }

    /// Total number of copies in the order.
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: a cart's item count fits in a u32.
        self.lines.iter().map(|line| line.quantity).sum()
    }

    /// True if the order has no lines (the cart was empty).
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// Why a checkout failed. When it fails, stock is left unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CheckoutError {
    /// There aren't enough copies of `isbn` in stock. If several ISBNs are
    /// short, this is the first one in cart order.
    InsufficientStock {
        isbn: Isbn,
        requested: u32,
        available: u32,
    },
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
        }
    }
}

impl std::error::Error for CheckoutError {}

/// How many copies of each ISBN the store has in stock.
///
/// Inventory is independent of the [`Catalog`](crate::Catalog): any valid
/// ISBN can be stocked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    /// Only ISBNs with stock > 0 are stored.
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    pub fn new() -> Inventory {
        Inventory::default()
    }

    /// Adds `quantity` copies of `isbn` to stock. Restocking 0 does nothing.
    ///
    /// # Panics
    ///
    /// Panics if the stock of `isbn` would exceed `u32::MAX`.
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) {
        if quantity == 0 {
            return;
        }
        // Compute before mutating so a panic leaves the inventory unchanged.
        let new_stock = self
            .stock_of(&isbn)
            .checked_add(quantity)
            .expect("inventory stock overflowed u32");
        self.stock.insert(isbn, new_stock);
    }

    /// Copies of `isbn` in stock; 0 for ISBNs never stocked.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes every copy in `cart` from stock, all or nothing.
    ///
    /// If any ISBN is short, nothing is removed and the first short ISBN (in
    /// cart order) is reported. On success, returns an [`Order`] with the
    /// cart's lines. Checking out an empty cart succeeds with an empty order.
    ///
    /// The cart itself is not modified; clear it yourself if needed.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, CheckoutError> {
        // Validate everything first so a failure leaves stock untouched.
        // A cart has one line per ISBN, so each check is independent.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    const A: &str = "9780306406157";
    const B: &str = "9781861972712";
    const C: &str = "9780000000002";

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(s, q) in items {
            cart.add(isbn(s), q);
        }
        cart
    }

    fn order_lines(order: &Order) -> Vec<(String, u32)> {
        order
            .lines()
            .map(|l| (l.isbn().to_string(), l.quantity()))
            .collect()
    }

    #[test]
    fn new_inventory_has_no_stock() {
        let inv = Inventory::new();
        assert_eq!(inv.stock_of(&isbn(A)), 0);
    }

    #[test]
    fn restock_accumulates() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 3);
        inv.restock(isbn("978-0-306-40615-7"), 4);
        inv.restock(isbn(B), 0);
        assert_eq!(inv.stock_of(&isbn(A)), 7);
        assert_eq!(inv.stock_of(&isbn(B)), 0);
    }

    #[test]
    #[should_panic(expected = "inventory stock overflowed u32")]
    fn restock_overflow_panics() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), u32::MAX);
        inv.restock(isbn(A), 1);
    }

    #[test]
    fn checkout_removes_stock_and_returns_order() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 5);
        inv.restock(isbn(B), 2);
        inv.restock(isbn(C), 1);

        let order = inv.checkout(&cart(&[(B, 2), (A, 3)])).unwrap();
        assert_eq!(
            order_lines(&order),
            [(B.to_string(), 2), (A.to_string(), 3)]
        );
        assert_eq!(order.item_count(), 5);
        assert_eq!(order.quantity_of(&isbn(A)), 3);
        assert_eq!(order.quantity_of(&isbn(C)), 0);

        assert_eq!(inv.stock_of(&isbn(A)), 2);
        assert_eq!(inv.stock_of(&isbn(B)), 0);
        assert_eq!(inv.stock_of(&isbn(C)), 1);
    }

    #[test]
    fn checkout_failure_reports_shortage_and_changes_nothing() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 5);
        inv.restock(isbn(B), 2);
        let before = inv.clone();

        // A is fine and comes first; B is short.
        let err = inv.checkout(&cart(&[(A, 4), (B, 3)])).unwrap_err();
        assert_eq!(
            err,
            CheckoutError::InsufficientStock {
                isbn: isbn(B),
                requested: 3,
                available: 2,
            }
        );
        assert_eq!(
            err.to_string(),
            "not enough stock of ISBN 9781861972712: requested 3, available 2"
        );
        assert_eq!(inv, before);
        assert_eq!(inv.stock_of(&isbn(A)), 5);
    }

    #[test]
    fn checkout_reports_never_stocked_isbn_with_zero_available() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 5);
        assert_eq!(
            inv.checkout(&cart(&[(A, 1), (C, 1)])),
            Err(CheckoutError::InsufficientStock {
                isbn: isbn(C),
                requested: 1,
                available: 0,
            })
        );
        assert_eq!(inv.stock_of(&isbn(A)), 5);
    }

    #[test]
    fn checkout_reports_first_short_isbn_in_cart_order() {
        let mut inv = Inventory::new();
        let err = inv.checkout(&cart(&[(B, 1), (A, 1)])).unwrap_err();
        assert!(matches!(err, CheckoutError::InsufficientStock { isbn: i, .. } if i == isbn(B)));
    }

    #[test]
    fn checkout_exact_stock_succeeds() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 3);
        inv.checkout(&cart(&[(A, 3)])).unwrap();
        assert_eq!(inv.stock_of(&isbn(A)), 0);
        // Now sold out.
        assert!(inv.checkout(&cart(&[(A, 1)])).is_err());
        // Restocking after selling out works.
        inv.restock(isbn(A), 1);
        assert!(inv.checkout(&cart(&[(A, 1)])).is_ok());
    }

    #[test]
    fn checkout_empty_cart_gives_empty_order() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 1);
        let order = inv.checkout(&Cart::new()).unwrap();
        assert!(order.is_empty());
        assert_eq!(order.item_count(), 0);
        assert_eq!(inv.stock_of(&isbn(A)), 1);
    }

    #[test]
    fn checkout_does_not_modify_cart() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 2);
        let c = cart(&[(A, 2)]);
        inv.checkout(&c).unwrap();
        assert_eq!(c.item_count(), 2);
    }
}
