//! The shopping cart.

use std::fmt;

use crate::catalog::Catalog;
use crate::isbn::Isbn;

/// One ISBN in a cart and how many copies of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CartLine {
    isbn: Isbn,
    quantity: u32,
}

impl CartLine {
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Number of copies; always at least 1.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// Errors from cart operations.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CartError {
    /// The cart holds an ISBN that is not in the catalog.
    UnknownIsbn(Isbn),
    /// Adding would make the cart's total number of copies exceed `u32::MAX`.
    QuantityOverflow,
    /// The subtotal does not fit in a `u64` number of cents.
    SubtotalOverflow,
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CartError::UnknownIsbn(isbn) => {
                write!(f, "cart contains ISBN {isbn}, which is not in the catalog")
            }
            CartError::QuantityOverflow => write!(f, "cart quantity is too large"),
            CartError::SubtotalOverflow => write!(f, "cart subtotal is too large"),
        }
    }
}

impl std::error::Error for CartError {}

/// A shopping cart: ISBNs with quantities, kept in the order each ISBN was
/// first added.
///
/// The cart does not check ISBNs against a catalog when they are added; that
/// happens in [`Cart::subtotal_cents`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cart {
    // Invariants: each ISBN appears at most once, every quantity is >= 1,
    // and the sum of quantities fits in a u32.
    lines: Vec<CartLine>,
}

impl Cart {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn`. If the ISBN is already in the cart its
    /// quantity increases and it keeps its original position.
    ///
    /// Adding 0 copies does nothing. Fails with [`CartError::QuantityOverflow`]
    /// (leaving the cart unchanged) if the cart's total number of copies would
    /// exceed `u32::MAX`.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), CartError> {
        if quantity == 0 {
            return Ok(());
        }
        self.item_count()
            .checked_add(quantity)
            .ok_or(CartError::QuantityOverflow)?;
        match self.lines.iter_mut().find(|l| l.isbn == isbn) {
            // Cannot overflow: this line's quantity is at most item_count().
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
        Ok(())
    }

    /// Removes `isbn` from the cart entirely, returning how many copies were
    /// removed, or `None` if it was not in the cart.
    pub fn remove(&mut self, isbn: &Isbn) -> Option<u32> {
        let index = self.lines.iter().position(|l| &l.isbn == isbn)?;
        Some(self.lines.remove(index).quantity)
    }

    /// Total number of copies across all ISBNs.
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: `add` keeps the total within u32.
        self.lines.iter().map(|l| l.quantity).sum()
    }

    /// Each ISBN with its quantity, in the order ISBNs were first added.
    pub fn lines(&self) -> &[CartLine] {
        &self.lines
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Sum of price times quantity over all lines, in cents.
    ///
    /// Fails with [`CartError::UnknownIsbn`] naming the first ISBN (in line
    /// order) that is not in `catalog`, or [`CartError::SubtotalOverflow`] if
    /// the total does not fit in a `u64`. An empty cart's subtotal is 0.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, CartError> {
        let mut total: u64 = 0;
        for line in &self.lines {
            let book = catalog
                .get(&line.isbn)
                .ok_or(CartError::UnknownIsbn(line.isbn))?;
            total = book
                .price_cents()
                .checked_mul(u64::from(line.quantity))
                .and_then(|cost| total.checked_add(cost))
                .ok_or(CartError::SubtotalOverflow)?;
        }
        Ok(total)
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

    fn catalog() -> Catalog {
        let mut c = Catalog::new();
        c.add(isbn(A), "Book A", "Ann", 1000).unwrap();
        c.add(isbn(B), "Book B", "Bob", 250).unwrap();
        c
    }

    fn summary(cart: &Cart) -> Vec<(String, u32)> {
        cart.lines()
            .iter()
            .map(|l| (l.isbn().to_string(), l.quantity()))
            .collect()
    }

    #[test]
    fn new_cart_is_empty() {
        let cart = Cart::new();
        assert!(cart.is_empty());
        assert_eq!(cart.item_count(), 0);
        assert!(cart.lines().is_empty());
        assert_eq!(cart.subtotal_cents(&catalog()), Ok(0));
    }

    #[test]
    fn add_accumulates_and_keeps_first_added_order() {
        let mut cart = Cart::new();
        cart.add(isbn(B), 1).unwrap();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn("978-1-86197-271-2"), 3).unwrap(); // same as B
        assert_eq!(summary(&cart), [(B.to_string(), 4), (A.to_string(), 2)]);
        assert_eq!(cart.item_count(), 6);
    }

    #[test]
    fn adding_zero_does_nothing() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 0).unwrap();
        assert!(cart.is_empty());
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(A), 0).unwrap();
        assert_eq!(summary(&cart), [(A.to_string(), 2)]);
    }

    #[test]
    fn remove_takes_out_whole_line() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 1).unwrap();
        cart.add(isbn(C), 5).unwrap();
        assert_eq!(cart.remove(&isbn(B)), Some(1));
        assert_eq!(summary(&cart), [(A.to_string(), 2), (C.to_string(), 5)]);
        assert_eq!(cart.item_count(), 7);
        assert_eq!(cart.remove(&isbn(B)), None);
    }

    #[test]
    fn re_adding_after_remove_goes_to_end() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(B), 1).unwrap();
        cart.remove(&isbn(A));
        cart.add(isbn(A), 3).unwrap();
        assert_eq!(summary(&cart), [(B.to_string(), 1), (A.to_string(), 3)]);
    }

    #[test]
    fn subtotal_sums_price_times_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 3).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog()), Ok(2 * 1000 + 3 * 250));
    }

    #[test]
    fn subtotal_reports_unknown_isbn() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(C), 1).unwrap();
        assert_eq!(
            cart.subtotal_cents(&catalog()),
            Err(CartError::UnknownIsbn(isbn(C)))
        );
    }

    #[test]
    fn quantity_overflow_rejected_and_cart_unchanged() {
        let mut cart = Cart::new();
        cart.add(isbn(A), u32::MAX - 1).unwrap();
        // Across different lines, the total still may not exceed u32::MAX.
        assert_eq!(cart.add(isbn(B), 2), Err(CartError::QuantityOverflow));
        assert_eq!(cart.add(isbn(A), 2), Err(CartError::QuantityOverflow));
        assert_eq!(summary(&cart), [(A.to_string(), u32::MAX - 1)]);
        cart.add(isbn(B), 1).unwrap();
        assert_eq!(cart.item_count(), u32::MAX);
    }

    #[test]
    fn subtotal_overflow_reported() {
        let mut cat = Catalog::new();
        cat.add(isbn(A), "Pricey", "Ann", u64::MAX).unwrap();
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        assert_eq!(cart.subtotal_cents(&cat), Err(CartError::SubtotalOverflow));
    }
}
