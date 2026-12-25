//! Stock tracking and checkout.

use std::collections::HashMap;
use std::fmt;

use crate::cart::Cart;
use crate::isbn::Isbn;

/// Errors from inventory operations.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum InventoryError {
    /// Checkout failed because there are not enough copies of `isbn`.
    InsufficientStock {
        isbn: Isbn,
        requested: u32,
        available: u32,
    },
    /// Restocking would take the stock of `isbn` above `u32::MAX`.
    StockOverflow { isbn: Isbn },
}

impl fmt::Display for InventoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InventoryError::InsufficientStock {
                isbn,
                requested,
                available,
            } => write!(
                f,
                "not enough stock of ISBN {isbn}: requested {requested}, available {available}"
            ),
            InventoryError::StockOverflow { isbn } => {
                write!(f, "stock of ISBN {isbn} would exceed the maximum")
            }
        }
    }
}

impl std::error::Error for InventoryError {}

/// One ISBN in an order and how many copies were bought.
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

/// The result of a successful checkout: the ISBNs and quantities bought, in
/// the cart's line order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    lines: Vec<OrderLine>,
}

impl Order {
    pub fn lines(&self) -> &[OrderLine] {
        &self.lines
    }

    /// Total number of copies bought.
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: copied from a cart, whose total fits in a u32.
        self.lines.iter().map(|l| l.quantity).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// Copies in stock per ISBN.
///
/// The inventory is independent of the catalog: any valid ISBN can be
/// stocked.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn` to stock. Fails with
    /// [`InventoryError::StockOverflow`], leaving stock unchanged, if the
    /// result would exceed `u32::MAX`.
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) -> Result<(), InventoryError> {
        let current = self.stock_of(&isbn);
        let new = current
            .checked_add(quantity)
            .ok_or(InventoryError::StockOverflow { isbn })?;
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
    /// If any ISBN is short, fails with [`InventoryError::InsufficientStock`]
    /// for the first such ISBN in cart order and leaves stock unchanged.
    /// The cart itself is not modified. Checking out an empty cart succeeds
    /// with an empty order.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, InventoryError> {
        // Validate everything first. Cart ISBNs are unique, so each line can
        // be checked against stock independently.
        for line in cart.lines() {
            let available = self.stock_of(line.isbn());
            if available < line.quantity() {
                return Err(InventoryError::InsufficientStock {
                    isbn: *line.isbn(),
                    requested: line.quantity(),
                    available,
                });
            }
        }
        let mut lines = Vec::with_capacity(cart.lines().len());
        for line in cart.lines() {
            let isbn = *line.isbn();
            let remaining = self.stock_of(&isbn) - line.quantity();
            if remaining == 0 {
                self.stock.remove(&isbn);
            } else {
                self.stock.insert(isbn, remaining);
            }
            lines.push(OrderLine {
                isbn,
                quantity: line.quantity(),
            });
        }
        Ok(Order { lines })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "9780306406157";
    const B: &str = "9781861972712";
    const C: &str = "9783161484100";

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(s, q) in items {
            cart.add(isbn(s), q).unwrap();
        }
        cart
    }

    fn summary(order: &Order) -> Vec<(String, u32)> {
        order
            .lines()
            .iter()
            .map(|l| (l.isbn().to_string(), l.quantity()))
            .collect()
    }

    #[test]
    fn unknown_isbn_has_zero_stock() {
        assert_eq!(Inventory::new().stock_of(&isbn(A)), 0);
    }

    #[test]
    fn restock_accumulates() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 3).unwrap();
        inv.restock(isbn("978-0-306-40615-7"), 4).unwrap();
        inv.restock(isbn(B), 0).unwrap();
        assert_eq!(inv.stock_of(&isbn(A)), 7);
        assert_eq!(inv.stock_of(&isbn(B)), 0);
    }

    #[test]
    fn restock_overflow_rejected() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), u32::MAX).unwrap();
        assert_eq!(
            inv.restock(isbn(A), 1),
            Err(InventoryError::StockOverflow { isbn: isbn(A) })
        );
        assert_eq!(inv.stock_of(&isbn(A)), u32::MAX);
    }

    #[test]
    fn checkout_removes_stock_and_returns_order() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 5).unwrap();
        inv.restock(isbn(B), 2).unwrap();
        let c = cart(&[(B, 2), (A, 3)]);

        let order = inv.checkout(&c).unwrap();
        assert_eq!(summary(&order), [(B.to_string(), 2), (A.to_string(), 3)]);
        assert_eq!(order.item_count(), 5);
        assert_eq!(inv.stock_of(&isbn(A)), 2);
        assert_eq!(inv.stock_of(&isbn(B)), 0);
        // Cart is untouched.
        assert_eq!(c.item_count(), 5);
    }

    #[test]
    fn insufficient_stock_changes_nothing() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 5).unwrap();
        inv.restock(isbn(B), 1).unwrap();
        // A is fine and comes first; B is short.
        let c = cart(&[(A, 3), (B, 2)]);

        assert_eq!(
            inv.checkout(&c),
            Err(InventoryError::InsufficientStock {
                isbn: isbn(B),
                requested: 2,
                available: 1,
            })
        );
        assert_eq!(inv.stock_of(&isbn(A)), 5);
        assert_eq!(inv.stock_of(&isbn(B)), 1);
    }

    #[test]
    fn never_stocked_isbn_reports_zero_available() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 5).unwrap();
        assert_eq!(
            inv.checkout(&cart(&[(A, 1), (C, 4)])),
            Err(InventoryError::InsufficientStock {
                isbn: isbn(C),
                requested: 4,
                available: 0,
            })
        );
        assert_eq!(inv.stock_of(&isbn(A)), 5);
    }

    #[test]
    fn first_short_isbn_in_cart_order_is_reported() {
        let mut inv = Inventory::new();
        let err = inv.checkout(&cart(&[(B, 1), (A, 1)])).unwrap_err();
        assert!(matches!(
            err,
            InventoryError::InsufficientStock { isbn: i, .. } if i == isbn(B)
        ));
    }

    #[test]
    fn exact_stock_succeeds_and_second_checkout_fails() {
        let mut inv = Inventory::new();
        inv.restock(isbn(A), 2).unwrap();
        let c = cart(&[(A, 2)]);
        inv.checkout(&c).unwrap();
        assert_eq!(
            inv.checkout(&c),
            Err(InventoryError::InsufficientStock {
                isbn: isbn(A),
                requested: 2,
                available: 0,
            })
        );
    }

    #[test]
    fn empty_cart_gives_empty_order() {
        let mut inv = Inventory::new();
        let order = inv.checkout(&Cart::new()).unwrap();
        assert!(order.is_empty());
        assert_eq!(order.item_count(), 0);
    }

    #[test]
    fn error_message_names_details() {
        let msg = InventoryError::InsufficientStock {
            isbn: isbn(A),
            requested: 3,
            available: 1,
        }
        .to_string();
        assert!(msg.contains(A) && msg.contains('3') && msg.contains('1'));
    }
}
