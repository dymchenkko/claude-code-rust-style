//! Stock tracking and checkout.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use crate::cart::Cart;
use crate::isbn::Isbn;

/// How many copies of each ISBN are in stock.
///
/// The inventory is independent of the [`Catalog`](crate::Catalog): it can
/// hold stock for any ISBN.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Inventory, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 5)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2)?;
/// let order = inventory.checkout(&cart)?;
///
/// assert_eq!(order.item_count(), 2);
/// assert_eq!(inventory.stock_of(&isbn), 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, Default)]
pub struct Inventory {
    /// Stock per ISBN. ISBNs with no stock are absent rather than mapped to 0.
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    /// Creates an inventory with no stock.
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
        let new_stock = self
            .stock_of(&isbn)
            .checked_add(quantity)
            .ok_or_else(|| StockOverflowError { isbn: isbn.clone() })?;
        self.stock.insert(isbn, new_stock);
        Ok(())
    }

    /// Returns the number of copies of `isbn` in stock, or 0 if there are
    /// none or the ISBN has never been stocked.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes all of `cart`'s copies from stock and returns the resulting
    /// [`Order`].
    ///
    /// This is all-or-nothing: either every line is removed from stock, or
    /// none are. The cart itself is not modified. Checking out an empty cart
    /// succeeds with an empty order.
    ///
    /// # Errors
    ///
    /// Returns [`CheckoutError::InsufficientStock`] if any ISBN in the cart
    /// has fewer copies in stock than the cart requests. If several are short,
    /// the one earliest in [`Cart::lines`] is reported. The inventory is left
    /// unchanged in that case.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, CheckoutError> {
        // Cart ISBNs are unique, so each line can be checked independently.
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

/// The result of a successful [`Inventory::checkout`]: what was bought.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    /// In the same order as the cart's lines.
    lines: Vec<OrderLine>,
}

impl Order {
    /// Returns the order's lines, in the same order as the cart they came
    /// from. Each ISBN appears once.
    pub fn lines(&self) -> &[OrderLine] {
        &self.lines
    }

    /// Returns the total number of copies bought.
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: carts keep their total within `u32::MAX`.
        self.lines.iter().map(|line| line.quantity).sum()
    }

    /// Returns whether the order has no lines.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// One line of an [`Order`]: an ISBN and how many copies were bought.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderLine {
    isbn: Isbn,
    quantity: u32,
}

impl OrderLine {
    /// Returns the ISBN bought.
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies bought. Always at least 1.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// Returned by [`Inventory::restock`] when an ISBN's stock would exceed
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
        write!(
            f,
            "stock of ISBN {} would exceed {} copies",
            self.isbn,
            u32::MAX
        )
    }
}

impl Error for StockOverflowError {}

/// The reason [`Inventory::checkout`] failed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CheckoutError {
    /// The cart asked for more copies of an ISBN than are in stock.
    InsufficientStock {
        /// The ISBN that was short.
        isbn: Isbn,
        /// How many copies the cart asked for.
        requested: u32,
        /// How many copies were in stock.
        available: u32,
    },
}

impl fmt::Display for CheckoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InsufficientStock {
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

impl Error for CheckoutError {}

#[cfg(test)]
mod tests {
    use super::*;

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9781566199094";
    const ISBN_C: &str = "9780000000040";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn cart(lines: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in lines {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    fn inventory(stock: &[(&str, u32)]) -> Inventory {
        let mut inventory = Inventory::new();
        for &(text, quantity) in stock {
            inventory.restock(isbn(text), quantity).unwrap();
        }
        inventory
    }

    fn order_contents(order: &Order) -> Vec<(String, u32)> {
        order
            .lines()
            .iter()
            .map(|line| (line.isbn().to_string(), line.quantity()))
            .collect()
    }

    fn pairs(expected: &[(&str, u32)]) -> Vec<(String, u32)> {
        expected
            .iter()
            .map(|&(isbn, quantity)| (isbn.to_string(), quantity))
            .collect()
    }

    #[test]
    fn unknown_isbn_has_zero_stock() {
        assert_eq!(Inventory::new().stock_of(&isbn(ISBN_A)), 0);
    }

    #[test]
    fn restock_adds_to_stock() {
        let mut inventory = Inventory::new();
        inventory.restock(isbn(ISBN_A), 3).unwrap();
        inventory.restock(isbn("978-0-306-40615-7"), 4).unwrap();
        inventory.restock(isbn(ISBN_B), 1).unwrap();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 7);
        assert_eq!(inventory.stock_of(&isbn(ISBN_B)), 1);
        assert_eq!(inventory.stock_of(&isbn(ISBN_C)), 0);
    }

    #[test]
    fn restock_zero_does_nothing() {
        let mut inventory = Inventory::new();
        inventory.restock(isbn(ISBN_A), 0).unwrap();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 0);
    }

    #[test]
    fn restock_rejects_overflow() {
        let mut inventory = inventory(&[(ISBN_A, u32::MAX - 1)]);
        assert_eq!(
            inventory.restock(isbn(ISBN_A), 2),
            Err(StockOverflowError { isbn: isbn(ISBN_A) })
        );
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), u32::MAX - 1);
        inventory.restock(isbn(ISBN_A), 1).unwrap();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), u32::MAX);
    }

    #[test]
    fn checkout_removes_stock_and_returns_order() {
        let mut inventory = inventory(&[(ISBN_A, 5), (ISBN_B, 2), (ISBN_C, 1)]);
        let cart = cart(&[(ISBN_B, 2), (ISBN_A, 3)]);

        let order = inventory.checkout(&cart).unwrap();

        assert_eq!(order_contents(&order), pairs(&[(ISBN_B, 2), (ISBN_A, 3)]));
        assert_eq!(order.item_count(), 5);
        assert!(!order.is_empty());
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 2);
        assert_eq!(inventory.stock_of(&isbn(ISBN_B)), 0);
        assert_eq!(inventory.stock_of(&isbn(ISBN_C)), 1);
    }

    #[test]
    fn checkout_leaves_cart_unchanged() {
        let mut inventory = inventory(&[(ISBN_A, 5)]);
        let cart = cart(&[(ISBN_A, 2)]);
        inventory.checkout(&cart).unwrap();
        assert_eq!(cart.item_count(), 2);
    }

    #[test]
    fn checkout_of_empty_cart_returns_empty_order() {
        let mut inventory = inventory(&[(ISBN_A, 1)]);
        let order = inventory.checkout(&Cart::new()).unwrap();
        assert!(order.is_empty());
        assert_eq!(order.item_count(), 0);
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 1);
    }

    #[test]
    fn checkout_reports_short_isbn_and_removes_nothing() {
        let mut inventory = inventory(&[(ISBN_A, 5), (ISBN_B, 1)]);
        // ISBN_A comes first and is fine; ISBN_B is short.
        let cart = cart(&[(ISBN_A, 3), (ISBN_B, 2)]);

        assert_eq!(
            inventory.checkout(&cart),
            Err(CheckoutError::InsufficientStock {
                isbn: isbn(ISBN_B),
                requested: 2,
                available: 1,
            })
        );
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 5);
        assert_eq!(inventory.stock_of(&isbn(ISBN_B)), 1);
    }

    #[test]
    fn checkout_reports_unstocked_isbn_as_zero_available() {
        let mut inventory = inventory(&[(ISBN_A, 5)]);
        let cart = cart(&[(ISBN_A, 1), (ISBN_C, 4)]);
        assert_eq!(
            inventory.checkout(&cart),
            Err(CheckoutError::InsufficientStock {
                isbn: isbn(ISBN_C),
                requested: 4,
                available: 0,
            })
        );
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 5);
    }

    #[test]
    fn checkout_reports_first_short_isbn_in_cart_order() {
        let mut inventory = Inventory::new();
        let cart = cart(&[(ISBN_C, 1), (ISBN_A, 1)]);
        assert!(matches!(
            inventory.checkout(&cart),
            Err(CheckoutError::InsufficientStock { isbn: short, .. }) if short == isbn(ISBN_C)
        ));
    }

    #[test]
    fn checkout_can_take_exact_stock_then_fails() {
        let mut inventory = inventory(&[(ISBN_A, 2)]);
        let cart = cart(&[(ISBN_A, 2)]);
        inventory.checkout(&cart).unwrap();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 0);

        assert_eq!(
            inventory.checkout(&cart),
            Err(CheckoutError::InsufficientStock {
                isbn: isbn(ISBN_A),
                requested: 2,
                available: 0,
            })
        );

        inventory.restock(isbn(ISBN_A), 2).unwrap();
        assert!(inventory.checkout(&cart).is_ok());
    }

    #[test]
    fn errors_have_messages() {
        assert_eq!(
            CheckoutError::InsufficientStock {
                isbn: isbn(ISBN_A),
                requested: 3,
                available: 1,
            }
            .to_string(),
            "not enough stock of ISBN 9780306406157: requested 3, available 1"
        );
        let overflow = StockOverflowError { isbn: isbn(ISBN_A) };
        assert_eq!(overflow.isbn(), &isbn(ISBN_A));
        assert_eq!(
            overflow.to_string(),
            "stock of ISBN 9780306406157 would exceed 4294967295 copies"
        );
    }
}
