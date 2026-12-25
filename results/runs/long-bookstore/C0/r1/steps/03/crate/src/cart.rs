//! A customer's shopping cart.

use std::fmt;

use crate::catalog::Catalog;
use crate::isbn::Isbn;

/// One ISBN in a cart, with the number of copies.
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

/// Why a cart's subtotal could not be computed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SubtotalError {
    /// The cart holds an ISBN that is not in the catalog. If several are
    /// missing, this is the first one in line order.
    UnknownIsbn(Isbn),
    /// The subtotal does not fit in a `u64` number of cents.
    Overflow,
}

impl fmt::Display for SubtotalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SubtotalError::UnknownIsbn(isbn) => {
                write!(f, "ISBN {isbn} in the cart is not in the catalog")
            }
            SubtotalError::Overflow => write!(f, "cart subtotal is too large"),
        }
    }
}

impl std::error::Error for SubtotalError {}

/// A collection of ISBNs with quantities, kept in the order each ISBN was
/// first added.
///
/// The cart does not check ISBNs against a catalog when they are added; that
/// happens in [`Cart::subtotal_cents`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cart {
    lines: Vec<CartLine>,
    /// Sum of all line quantities; kept so `item_count` cannot overflow.
    item_count: u32,
}

impl Cart {
    pub fn new() -> Cart {
        Cart::default()
    }

    /// Adds `quantity` copies of `isbn`. If the ISBN is already in the cart
    /// its quantity is increased and it keeps its position; otherwise a new
    /// line is appended. Adding a quantity of 0 does nothing.
    ///
    /// # Panics
    ///
    /// Panics if the total number of copies in the cart would exceed
    /// `u32::MAX`.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) {
        if quantity == 0 {
            return;
        }
        self.item_count = self
            .item_count
            .checked_add(quantity)
            .expect("cart item count overflowed u32");
        match self.lines.iter_mut().find(|line| line.isbn == isbn) {
            // Cannot overflow: the line's quantity is part of `item_count`.
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
    }

    /// Removes `isbn` from the cart entirely, returning how many copies were
    /// removed, or `None` if it wasn't in the cart. Adding it again later
    /// puts it at the end.
    pub fn remove(&mut self, isbn: &Isbn) -> Option<u32> {
        let index = self.lines.iter().position(|line| &line.isbn == isbn)?;
        let line = self.lines.remove(index);
        self.item_count -= line.quantity;
        Some(line.quantity)
    }

    /// Total number of copies across all lines.
    pub fn item_count(&self) -> u32 {
        self.item_count
    }

    /// True if the cart has no lines.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The lines of the cart, in the order each ISBN was first added.
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &CartLine> + DoubleEndedIterator + '_ {
        self.lines.iter()
    }

    /// Sum of price times quantity over all lines, using prices from
    /// `catalog`. An empty cart has a subtotal of 0.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        self.lines.iter().try_fold(0u64, |total, line| {
            let book = catalog
                .get(&line.isbn)
                .ok_or_else(|| SubtotalError::UnknownIsbn(line.isbn.clone()))?;
            book.price_cents()
                .checked_mul(u64::from(line.quantity))
                .and_then(|line_total| total.checked_add(line_total))
                .ok_or(SubtotalError::Overflow)
        })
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

    fn lines(cart: &Cart) -> Vec<(String, u32)> {
        cart.lines()
            .map(|l| (l.isbn().to_string(), l.quantity()))
            .collect()
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Dune", "Frank Herbert", 1299).unwrap();
        catalog.add(isbn(B), "Emma", "Jane Austen", 500).unwrap();
        catalog
    }

    #[test]
    fn new_cart_is_empty() {
        let cart = Cart::new();
        assert_eq!(cart.item_count(), 0);
        assert!(cart.is_empty());
        assert_eq!(cart.lines().len(), 0);
        assert_eq!(cart.subtotal_cents(&Catalog::new()), Ok(0));
    }

    #[test]
    fn add_merges_same_isbn_and_keeps_first_added_order() {
        let mut cart = Cart::new();
        cart.add(isbn(B), 1);
        cart.add(isbn(A), 2);
        cart.add(isbn("978-1-86197-271-2"), 3);
        assert_eq!(lines(&cart), [(B.to_string(), 4), (A.to_string(), 2)]);
        assert_eq!(cart.item_count(), 6);
    }

    #[test]
    fn adding_zero_does_nothing() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 0);
        assert!(cart.is_empty());
        cart.add(isbn(A), 1);
        cart.add(isbn(A), 0);
        assert_eq!(lines(&cart), [(A.to_string(), 1)]);
    }

    #[test]
    fn remove_drops_whole_line() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2);
        cart.add(isbn(B), 3);
        cart.add(isbn(C), 1);
        assert_eq!(cart.remove(&isbn(B)), Some(3));
        assert_eq!(lines(&cart), [(A.to_string(), 2), (C.to_string(), 1)]);
        assert_eq!(cart.item_count(), 3);
        assert_eq!(cart.remove(&isbn(B)), None);
        assert_eq!(cart.item_count(), 3);
    }

    #[test]
    fn re_adding_after_remove_goes_to_end() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 1);
        cart.add(isbn(B), 1);
        cart.remove(&isbn(A));
        cart.add(isbn(A), 5);
        assert_eq!(lines(&cart), [(B.to_string(), 1), (A.to_string(), 5)]);
    }

    #[test]
    fn subtotal_multiplies_price_by_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2);
        cart.add(isbn(B), 3);
        assert_eq!(cart.subtotal_cents(&catalog()), Ok(2 * 1299 + 3 * 500));
    }

    #[test]
    fn subtotal_reports_unknown_isbn() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 1);
        cart.add(isbn(C), 1);
        let err = cart.subtotal_cents(&catalog()).unwrap_err();
        assert_eq!(err, SubtotalError::UnknownIsbn(isbn(C)));
        assert_eq!(
            err.to_string(),
            "ISBN 9780000000002 in the cart is not in the catalog"
        );
    }

    #[test]
    fn subtotal_reports_first_unknown_isbn_in_line_order() {
        let mut cart = Cart::new();
        cart.add(isbn(C), 1);
        cart.add(isbn(A), 1);
        cart.add(isbn(B), 1);
        let only_a = {
            let mut c = Catalog::new();
            c.add(isbn(A), "Dune", "Frank Herbert", 1).unwrap();
            c
        };
        assert_eq!(
            cart.subtotal_cents(&only_a),
            Err(SubtotalError::UnknownIsbn(isbn(C)))
        );
    }

    #[test]
    fn subtotal_overflow_is_an_error() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Pricey", "X", u64::MAX).unwrap();
        catalog.add(isbn(B), "Cheap", "Y", 1).unwrap();

        let mut cart = Cart::new();
        cart.add(isbn(A), 2);
        assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));

        let mut cart = Cart::new();
        cart.add(isbn(A), 1);
        cart.add(isbn(B), 1);
        assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));

        let mut cart = Cart::new();
        cart.add(isbn(A), 1);
        assert_eq!(cart.subtotal_cents(&catalog), Ok(u64::MAX));
    }

    #[test]
    fn item_count_up_to_u32_max() {
        let mut cart = Cart::new();
        cart.add(isbn(A), u32::MAX - 1);
        cart.add(isbn(B), 1);
        assert_eq!(cart.item_count(), u32::MAX);
    }

    #[test]
    #[should_panic(expected = "cart item count overflowed u32")]
    fn item_count_overflow_panics() {
        let mut cart = Cart::new();
        cart.add(isbn(A), u32::MAX);
        cart.add(isbn(B), 1);
    }
}
