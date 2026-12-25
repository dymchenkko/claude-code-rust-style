//! Stock levels and checkout.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use crate::cart::Cart;
use crate::isbn::Isbn;

/// The number of copies in stock for each ISBN.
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
/// let order = inventory.checkout(&cart).unwrap();
///
/// assert_eq!(order.item_count(), 2);
/// assert_eq!(inventory.stock_of(&isbn), 3);
/// ```
#[derive(Clone, Debug, Default)]
pub struct Inventory {
    /// Copies in stock per ISBN. ISBNs with no stock are absent.
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    /// Creates an inventory with no stock.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn` to stock.
    ///
    /// # Errors
    ///
    /// Returns [`RestockError::TooMuchStock`] if the stock of `isbn` would
    /// exceed `u32::MAX`. The inventory is left unchanged.
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) -> Result<(), RestockError> {
        if quantity == 0 {
            return Ok(());
        }
        let current = self.stock_of(&isbn);
        let Some(new_stock) = current.checked_add(quantity) else {
            return Err(RestockError::TooMuchStock {
                isbn,
                current,
                added: quantity,
            });
        };
        self.stock.insert(isbn, new_stock);
        Ok(())
    }

    /// Returns the number of copies of `isbn` in stock, or 0 if it has never
    /// been stocked.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes every copy in `cart` from stock, all or nothing.
    ///
    /// On success, returns an [`Order`] whose lines match the cart's lines, in
    /// the same order. The cart itself is not modified. An empty cart yields
    /// an empty order.
    ///
    /// # Errors
    ///
    /// Returns [`CheckoutError::InsufficientStock`] if any ISBN in the cart
    /// has fewer copies in stock than requested. If several are short, the
    /// first in cart order is reported. No stock is removed.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, CheckoutError> {
        // A cart holds each ISBN at most once, so checking each line against
        // current stock is enough to guarantee every removal below succeeds.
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

        let mut order_lines = Vec::with_capacity(cart.lines().len());
        for line in cart.lines() {
            let remaining = self.stock_of(line.isbn()) - line.quantity();
            if remaining == 0 {
                self.stock.remove(line.isbn());
            } else {
                self.stock.insert(line.isbn().clone(), remaining);
            }
            order_lines.push(OrderLine {
                isbn: line.isbn().clone(),
                quantity: line.quantity(),
            });
        }
        Ok(Order { lines: order_lines })
    }
}

/// One ISBN in an [`Order`] and the number of copies bought.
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

/// The books bought in a successful [`Inventory::checkout`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    lines: Vec<OrderLine>,
}

impl Order {
    /// Returns the ISBNs and quantities bought, in the cart's line order.
    pub fn lines(&self) -> &[OrderLine] {
        &self.lines
    }

    /// Returns the total number of copies bought.
    pub fn item_count(&self) -> u32 {
        // The lines came from a cart, whose total is known to fit in a u32.
        self.lines.iter().map(OrderLine::quantity).sum()
    }
}

/// The reason stock could not be added to an [`Inventory`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestockError {
    /// The stock of `isbn` would exceed `u32::MAX`.
    TooMuchStock {
        /// The ISBN being restocked.
        isbn: Isbn,
        /// The copies already in stock.
        current: u32,
        /// The copies that were to be added.
        added: u32,
    },
}

impl fmt::Display for RestockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooMuchStock {
                isbn,
                current,
                added,
            } => write!(
                f,
                "cannot add {added} copies of ISBN {isbn} to stock of {current}: \
                 stock would exceed u32::MAX"
            ),
        }
    }
}

impl Error for RestockError {}

/// The reason a cart could not be checked out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckoutError {
    /// There are not enough copies of `isbn` in stock.
    InsufficientStock {
        /// The ISBN that is short.
        isbn: Isbn,
        /// The copies requested by the cart.
        requested: u32,
        /// The copies in stock.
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

    const ISBN_A: &str = "978-0-306-40615-7";
    const ISBN_B: &str = "978-3-16-148410-0";
    const ISBN_C: &str = "979-10-90636-07-1";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn cart_with(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in items {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    fn inventory_with(items: &[(&str, u32)]) -> Inventory {
        let mut inventory = Inventory::new();
        for &(text, quantity) in items {
            inventory.restock(isbn(text), quantity).unwrap();
        }
        inventory
    }

    /// Returns the order's lines as `(isbn, quantity)` pairs.
    fn order_pairs(order: &Order) -> Vec<(String, u32)> {
        order
            .lines()
            .iter()
            .map(|line| (line.isbn().to_string(), line.quantity()))
            .collect()
    }

    #[test]
    fn unknown_isbn_has_zero_stock() {
        let inventory = Inventory::new();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 0);
    }

    #[test]
    fn restock_accumulates() {
        let mut inventory = Inventory::new();
        inventory.restock(isbn(ISBN_A), 3).unwrap();
        inventory.restock(isbn("9780306406157"), 4).unwrap();
        inventory.restock(isbn(ISBN_B), 0).unwrap();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 7);
        assert_eq!(inventory.stock_of(&isbn(ISBN_B)), 0);
    }

    #[test]
    fn restock_rejects_overflow_and_leaves_stock_unchanged() {
        let mut inventory = inventory_with(&[(ISBN_A, u32::MAX - 1)]);
        assert_eq!(
            inventory.restock(isbn(ISBN_A), 2),
            Err(RestockError::TooMuchStock {
                isbn: isbn(ISBN_A),
                current: u32::MAX - 1,
                added: 2,
            })
        );
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), u32::MAX - 1);
        inventory.restock(isbn(ISBN_A), 1).unwrap();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), u32::MAX);
    }

    #[test]
    fn checkout_removes_stock_and_returns_order() {
        let mut inventory = inventory_with(&[(ISBN_A, 5), (ISBN_B, 2), (ISBN_C, 1)]);
        let cart = cart_with(&[(ISBN_B, 2), (ISBN_A, 3)]);

        let order = inventory.checkout(&cart).unwrap();

        assert_eq!(
            order_pairs(&order),
            [
                ("9783161484100".to_string(), 2),
                ("9780306406157".to_string(), 3),
            ]
        );
        assert_eq!(order.item_count(), 5);
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 2);
        assert_eq!(inventory.stock_of(&isbn(ISBN_B)), 0);
        assert_eq!(inventory.stock_of(&isbn(ISBN_C)), 1);
        // The cart is untouched.
        assert_eq!(cart.item_count(), 5);
    }

    #[test]
    fn checkout_short_isbn_removes_nothing() {
        let mut inventory = inventory_with(&[(ISBN_A, 5), (ISBN_B, 1)]);
        // A is listed first and is in stock, so a non-atomic implementation
        // would have already removed it when B is found short.
        let cart = cart_with(&[(ISBN_A, 4), (ISBN_B, 3)]);

        assert_eq!(
            inventory.checkout(&cart),
            Err(CheckoutError::InsufficientStock {
                isbn: isbn(ISBN_B),
                requested: 3,
                available: 1,
            })
        );
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 5);
        assert_eq!(inventory.stock_of(&isbn(ISBN_B)), 1);
    }

    #[test]
    fn checkout_reports_never_stocked_isbn_as_zero_available() {
        let mut inventory = inventory_with(&[(ISBN_A, 5)]);
        let cart = cart_with(&[(ISBN_A, 1), (ISBN_C, 2)]);
        assert_eq!(
            inventory.checkout(&cart),
            Err(CheckoutError::InsufficientStock {
                isbn: isbn(ISBN_C),
                requested: 2,
                available: 0,
            })
        );
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 5);
    }

    #[test]
    fn checkout_reports_first_short_isbn_in_cart_order() {
        let mut inventory = inventory_with(&[(ISBN_A, 1), (ISBN_B, 1)]);
        let cart = cart_with(&[(ISBN_B, 2), (ISBN_A, 2)]);
        assert!(matches!(
            inventory.checkout(&cart),
            Err(CheckoutError::InsufficientStock { isbn: short, .. }) if short == isbn(ISBN_B)
        ));
    }

    #[test]
    fn checkout_of_exact_stock_succeeds() {
        let mut inventory = inventory_with(&[(ISBN_A, 3)]);
        let order = inventory.checkout(&cart_with(&[(ISBN_A, 3)])).unwrap();
        assert_eq!(order.item_count(), 3);
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 0);

        // Stock can be replenished after selling out.
        inventory.restock(isbn(ISBN_A), 2).unwrap();
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 2);
    }

    #[test]
    fn repeated_checkout_fails_once_stock_runs_out() {
        let mut inventory = inventory_with(&[(ISBN_A, 3)]);
        let cart = cart_with(&[(ISBN_A, 2)]);
        inventory.checkout(&cart).unwrap();
        assert_eq!(
            inventory.checkout(&cart),
            Err(CheckoutError::InsufficientStock {
                isbn: isbn(ISBN_A),
                requested: 2,
                available: 1,
            })
        );
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 1);
    }

    #[test]
    fn checkout_of_empty_cart_returns_empty_order() {
        let mut inventory = inventory_with(&[(ISBN_A, 3)]);
        let order = inventory.checkout(&Cart::new()).unwrap();
        assert!(order.lines().is_empty());
        assert_eq!(order.item_count(), 0);
        assert_eq!(inventory.stock_of(&isbn(ISBN_A)), 3);
    }

    #[test]
    fn errors_have_readable_messages() {
        assert_eq!(
            CheckoutError::InsufficientStock {
                isbn: isbn(ISBN_A),
                requested: 3,
                available: 1,
            }
            .to_string(),
            "not enough stock of ISBN 9780306406157: requested 3, available 1"
        );
        assert_eq!(
            RestockError::TooMuchStock {
                isbn: isbn(ISBN_A),
                current: 7,
                added: u32::MAX,
            }
            .to_string(),
            format!(
                "cannot add {} copies of ISBN 9780306406157 to stock of 7: \
                 stock would exceed u32::MAX",
                u32::MAX
            )
        );
    }
}
