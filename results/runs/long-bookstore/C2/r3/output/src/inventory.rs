//! Stock tracking and checkout.

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt;

use crate::{Cart, Isbn};

/// The number of copies of each book in stock.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Inventory, Isbn};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 5)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2)?;
/// let order = inventory.checkout(&cart)?;
///
/// assert_eq!(order.item_count(), 2);
/// assert_eq!(inventory.stock_of(&isbn), 3);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    /// Only ISBNs with at least one copy in stock have an entry.
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    /// Creates an inventory with nothing in stock.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of the given ISBN to stock.
    ///
    /// Restocking zero copies does nothing.
    ///
    /// # Errors
    ///
    /// Returns a [`RestockError`] if the stock of this ISBN would exceed
    /// [`u32::MAX`]. The stock is left unchanged.
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) -> Result<(), RestockError> {
        if quantity == 0 {
            return Ok(());
        }
        let current = self.stock_of(&isbn);
        let Some(new) = current.checked_add(quantity) else {
            return Err(RestockError::new(isbn, quantity, current));
        };
        self.stock.insert(isbn, new);
        Ok(())
    }

    /// Returns the number of copies of the given ISBN in stock, or 0 if there
    /// are none.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes the cart's copies from stock and returns the resulting
    /// [`Order`].
    ///
    /// This is all-or-nothing: either every line of the cart is taken from
    /// stock, or, if any ISBN is short, nothing is.
    ///
    /// The cart itself is not modified; callers will usually want to empty it
    /// after a successful checkout. An empty cart produces an empty order.
    ///
    /// # Errors
    ///
    /// Returns a [`CheckoutError`] if any ISBN in the cart has fewer copies in
    /// stock than the cart requests. [`CheckoutError::shortages`] lists every
    /// such ISBN with the quantity requested and available, in cart order.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Cart, Inventory, Isbn};
    ///
    /// let isbn = Isbn::parse("9780306406157").unwrap();
    /// let mut inventory = Inventory::new();
    /// inventory.restock(isbn.clone(), 1).unwrap();
    /// let mut cart = Cart::new();
    /// cart.add(isbn.clone(), 3).unwrap();
    ///
    /// let err = inventory.checkout(&cart).unwrap_err();
    /// let shortage = &err.shortages()[0];
    /// assert_eq!(shortage.isbn(), &isbn);
    /// assert_eq!(shortage.requested(), 3);
    /// assert_eq!(shortage.available(), 1);
    /// assert_eq!(inventory.stock_of(&isbn), 1); // unchanged
    /// ```
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, CheckoutError> {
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
            return Err(CheckoutError::new(shortages));
        }

        // Every line is covered, and a cart never repeats an ISBN, so each
        // subtraction below is in range.
        let mut lines = Vec::new();
        for line in cart.lines() {
            let isbn = line.isbn();
            let remaining = self.stock_of(isbn) - line.quantity();
            if remaining == 0 {
                self.stock.remove(isbn);
            } else {
                self.stock.insert(isbn.clone(), remaining);
            }
            lines.push(OrderLine {
                isbn: isbn.clone(),
                quantity: line.quantity(),
            });
        }
        Ok(Order { lines })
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

/// The books bought in a successful [`Inventory::checkout`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    /// In cart order, one per ISBN.
    lines: Vec<OrderLine>,
}

impl Order {
    /// Returns the order's lines, one per ISBN, in the order they appeared in
    /// the cart.
    pub fn lines(&self) -> impl Iterator<Item = &OrderLine> {
        self.lines.iter()
    }

    /// Returns the total number of copies bought.
    #[must_use]
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: the lines came from a cart, whose total fits in u32.
        self.lines.iter().map(|line| line.quantity).sum()
    }

    /// Returns `true` if the order contains no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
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
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies the cart requested.
    #[must_use]
    pub fn requested(&self) -> u32 {
        self.requested
    }

    /// Returns the number of copies in stock. Always less than
    /// [`requested`](Self::requested).
    #[must_use]
    pub fn available(&self) -> u32 {
        self.available
    }
}

impl fmt::Display for Shortage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ISBN {}: requested {}, available {}",
            self.isbn, self.requested, self.available
        )
    }
}

/// The error returned when [`Inventory::checkout`] fails.
///
/// When this error is returned, no stock has been removed.
#[derive(Debug)]
pub struct CheckoutError {
    /// Never empty.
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

    /// Returns `true` if the checkout failed because one or more ISBNs did not
    /// have enough stock. See [`shortages`](Self::shortages) for details.
    ///
    /// This is currently the only reason [`Inventory::checkout`] can fail.
    #[must_use]
    pub fn is_insufficient_stock(&self) -> bool {
        true
    }

    /// Returns every ISBN that did not have enough stock, in cart order.
    ///
    /// Never empty when [`is_insufficient_stock`](Self::is_insufficient_stock)
    /// is `true`.
    #[must_use]
    pub fn shortages(&self) -> &[Shortage] {
        &self.shortages
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for CheckoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not enough stock for checkout: ")?;
        for (i, shortage) in self.shortages.iter().enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            write!(f, "{shortage}")?;
        }
        Ok(())
    }
}

impl std::error::Error for CheckoutError {}

/// The error returned when [`Inventory::restock`] fails.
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

    /// Returns `true` if restocking would have made the stock exceed
    /// [`u32::MAX`].
    ///
    /// This is currently the only reason [`Inventory::restock`] can fail.
    #[must_use]
    pub fn is_too_much_stock(&self) -> bool {
        true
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

    /// Returns the stock of the ISBN, which was left unchanged.
    #[must_use]
    pub fn current_stock(&self) -> u32 {
        self.current
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for RestockError {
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

impl std::error::Error for RestockError {}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9781861972712";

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

    fn order_pairs(order: &Order) -> Vec<(String, u32)> {
        order
            .lines()
            .map(|line| (line.isbn().to_string(), line.quantity()))
            .collect()
    }

    #[test]
    fn unknown_isbn_has_no_stock() {
        let inventory = Inventory::new();
        assert_eq!(inventory.stock_of(&isbn(A)), 0);
    }

    #[test]
    fn restock_accumulates() {
        let mut inventory = Inventory::new();
        inventory.restock(isbn(A), 3).unwrap();
        inventory.restock(isbn("978-0-306-40615-7"), 4).unwrap();
        inventory.restock(isbn(B), 0).unwrap();
        assert_eq!(inventory.stock_of(&isbn(A)), 7);
        assert_eq!(inventory.stock_of(&isbn(B)), 0);
        assert_eq!(inventory, self::inventory(&[(A, 7)]));
    }

    #[test]
    fn restock_rejects_overflow_and_leaves_stock_unchanged() {
        let mut inventory = inventory(&[(A, u32::MAX - 1)]);
        let err = inventory.restock(isbn(A), 2).unwrap_err();
        assert!(err.is_too_much_stock());
        assert_eq!(err.isbn(), &isbn(A));
        assert_eq!(err.quantity(), 2);
        assert_eq!(err.current_stock(), u32::MAX - 1);
        assert!(err.to_string().contains(A), "{err}");
        assert_eq!(inventory.stock_of(&isbn(A)), u32::MAX - 1);

        inventory.restock(isbn(A), 1).unwrap();
        assert_eq!(inventory.stock_of(&isbn(A)), u32::MAX);
    }

    #[test]
    fn checkout_removes_stock_and_returns_order() {
        let mut inventory = inventory(&[(A, 5), (B, 2), (C, 1)]);
        let cart = cart(&[(B, 2), (A, 3)]);

        let order = inventory.checkout(&cart).unwrap();
        assert_eq!(order_pairs(&order), [(B.to_owned(), 2), (A.to_owned(), 3)]);
        assert_eq!(order.item_count(), 5);
        assert!(!order.is_empty());

        assert_eq!(inventory.stock_of(&isbn(A)), 2);
        assert_eq!(inventory.stock_of(&isbn(B)), 0);
        assert_eq!(inventory.stock_of(&isbn(C)), 1);
        // The cart is untouched.
        assert_eq!(cart.item_count(), 5);
    }

    #[test]
    fn checkout_of_exact_stock_succeeds_and_restock_after_works() {
        let mut inventory = inventory(&[(A, 2)]);
        inventory.checkout(&cart(&[(A, 2)])).unwrap();
        assert_eq!(inventory.stock_of(&isbn(A)), 0);
        assert_eq!(inventory, Inventory::new());
        inventory.restock(isbn(A), 1).unwrap();
        assert_eq!(inventory.stock_of(&isbn(A)), 1);
    }

    #[test]
    fn short_isbn_fails_and_removes_nothing() {
        let mut inventory = inventory(&[(A, 5), (B, 1)]);
        let before = inventory.clone();
        let cart = cart(&[(A, 2), (B, 3)]);

        let err = inventory.checkout(&cart).unwrap_err();
        assert!(err.is_insufficient_stock());
        let [shortage] = err.shortages() else {
            panic!("expected one shortage, got {:?}", err.shortages());
        };
        assert_eq!(shortage.isbn(), &isbn(B));
        assert_eq!(shortage.requested(), 3);
        assert_eq!(shortage.available(), 1);

        assert_eq!(inventory, before, "failed checkout must not touch stock");
    }

    #[test]
    fn every_shortage_is_reported_in_cart_order() {
        let mut inventory = inventory(&[(A, 1), (B, 10)]);
        // C is unknown to the inventory entirely.
        let cart = cart(&[(C, 4), (B, 2), (A, 2)]);

        let err = inventory.checkout(&cart).unwrap_err();
        let got: Vec<(String, u32, u32)> = err
            .shortages()
            .iter()
            .map(|s| (s.isbn().to_string(), s.requested(), s.available()))
            .collect();
        assert_eq!(got, [(C.to_owned(), 4, 0), (A.to_owned(), 2, 1)]);

        let msg = err.to_string();
        assert!(
            msg.contains(C) && msg.contains(A) && !msg.contains(B),
            "{msg}"
        );
        assert_eq!(inventory.stock_of(&isbn(B)), 10);
    }

    #[test]
    fn empty_cart_gives_empty_order() {
        let mut inventory = inventory(&[(A, 1)]);
        let order = inventory.checkout(&Cart::new()).unwrap();
        assert!(order.is_empty());
        assert_eq!(order.item_count(), 0);
        assert_eq!(inventory.stock_of(&isbn(A)), 1);
    }

    #[test]
    fn repeated_checkouts_draw_down_stock() {
        let mut inventory = inventory(&[(A, 3)]);
        let cart = cart(&[(A, 2)]);
        inventory.checkout(&cart).unwrap();
        let err = inventory.checkout(&cart).unwrap_err();
        assert_eq!(err.shortages()[0].available(), 1);
        assert_eq!(inventory.stock_of(&isbn(A)), 1);
    }

    #[test]
    fn errors_are_send_sync_and_std_error() {
        fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
        assert_traits::<CheckoutError>();
        assert_traits::<RestockError>();
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_traits<T: Send + Sync>() {}
        assert_traits::<Inventory>();
        assert_traits::<Order>();
        assert_traits::<OrderLine>();
        assert_traits::<Shortage>();
    }
}
