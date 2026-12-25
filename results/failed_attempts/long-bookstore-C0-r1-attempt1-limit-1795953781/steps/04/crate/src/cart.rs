//! A customer's shopping cart.

use std::error::Error;
use std::fmt;

use crate::catalog::Catalog;
use crate::isbn::Isbn;

/// One ISBN in a cart and how many copies of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// Why copies could not be added to a cart.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AddToCartError {
    /// Adding would take the cart's total number of copies past `u32::MAX`.
    /// The cart is unchanged.
    TooManyCopies,
}

impl fmt::Display for AddToCartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AddToCartError::TooManyCopies => {
                write!(f, "cart cannot hold more than {} copies", u32::MAX)
            }
        }
    }
}

impl Error for AddToCartError {}

/// Why a cart's subtotal could not be computed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SubtotalError {
    /// The cart holds an ISBN that is not in the catalog. If several are missing,
    /// this is the first one in line order.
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

impl Error for SubtotalError {}

/// A shopping cart: ISBNs with quantities, in the order each ISBN was first added.
///
/// The cart does not check ISBNs against a catalog when they are added; unknown
/// ISBNs are reported by [`Cart::subtotal_cents`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cart {
    lines: Vec<CartLine>,
    /// Sum of all line quantities; kept so `add` can reject overflow cheaply.
    item_count: u32,
}

impl Cart {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn`. If the ISBN is already in the cart its
    /// quantity increases and it keeps its position; otherwise it goes at the end.
    ///
    /// Adding zero copies does nothing (it does not create an empty line).
    /// Fails, leaving the cart unchanged, if the total copies would exceed `u32::MAX`.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), AddToCartError> {
        if quantity == 0 {
            return Ok(());
        }
        let new_count = self
            .item_count
            .checked_add(quantity)
            .ok_or(AddToCartError::TooManyCopies)?;
        // Each line's quantity is at most the total, so it cannot overflow either.
        match self.lines.iter_mut().find(|line| line.isbn == isbn) {
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
        self.item_count = new_count;
        Ok(())
    }

    /// Removes `isbn` from the cart entirely. Returns whether it was in the cart.
    /// Other lines keep their order; adding the ISBN again puts it at the end.
    pub fn remove(&mut self, isbn: &Isbn) -> bool {
        match self.lines.iter().position(|line| &line.isbn == isbn) {
            Some(i) => {
                let line = self.lines.remove(i);
                self.item_count -= line.quantity;
                true
            }
            None => false,
        }
    }

    /// Total number of copies across all lines.
    pub fn item_count(&self) -> u32 {
        self.item_count
    }

    /// Each ISBN with its quantity, in the order ISBNs were first added.
    pub fn lines(&self) -> &[CartLine] {
        &self.lines
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Sum of price × quantity over all lines, using prices from `catalog`.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        self.lines.iter().try_fold(0u64, |total, line| {
            let book = catalog
                .get(&line.isbn)
                .ok_or(SubtotalError::UnknownIsbn(line.isbn))?;
            book.price_cents()
                .checked_mul(u64::from(line.quantity))
                .and_then(|cost| total.checked_add(cost))
                .ok_or(SubtotalError::Overflow)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9780262033848";

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    fn summary(cart: &Cart) -> Vec<(String, u32)> {
        cart.lines()
            .iter()
            .map(|l| (l.isbn().to_string(), l.quantity()))
            .collect()
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Ann", 1000).unwrap();
        catalog.add(isbn(B), "B", "Bob", 250).unwrap();
        catalog
    }

    #[test]
    fn new_cart_is_empty() {
        let cart = Cart::new();
        assert!(cart.is_empty());
        assert_eq!(cart.item_count(), 0);
        assert!(cart.lines().is_empty());
        assert_eq!(cart.subtotal_cents(&Catalog::new()), Ok(0));
    }

    #[test]
    fn add_accumulates_and_keeps_first_added_order() {
        let mut cart = Cart::new();
        cart.add(isbn(B), 1).unwrap();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 3).unwrap();
        assert_eq!(summary(&cart), [(B.to_string(), 4), (A.to_string(), 2)]);
        assert_eq!(cart.item_count(), 6);
    }

    #[test]
    fn hyphenation_does_not_create_separate_lines() {
        let mut cart = Cart::new();
        cart.add(isbn("978-0-306-40615-7"), 1).unwrap();
        cart.add(isbn(A), 1).unwrap();
        assert_eq!(summary(&cart), [(A.to_string(), 2)]);
    }

    #[test]
    fn adding_zero_is_a_no_op() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 0).unwrap();
        assert!(cart.is_empty());
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(A), 0).unwrap();
        assert_eq!(summary(&cart), [(A.to_string(), 2)]);
    }

    #[test]
    fn remove_deletes_whole_line() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 3).unwrap();
        cart.add(isbn(C), 1).unwrap();
        assert!(cart.remove(&isbn(B)));
        assert_eq!(summary(&cart), [(A.to_string(), 2), (C.to_string(), 1)]);
        assert_eq!(cart.item_count(), 3);

        assert!(!cart.remove(&isbn(B)));
        assert_eq!(cart.item_count(), 3);
    }

    #[test]
    fn re_adding_after_remove_goes_to_end() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 5).unwrap();
        cart.add(isbn(B), 1).unwrap();
        cart.remove(&isbn(A));
        cart.add(isbn(A), 1).unwrap();
        assert_eq!(summary(&cart), [(B.to_string(), 1), (A.to_string(), 1)]);
    }

    #[test]
    fn total_copies_cannot_overflow() {
        let mut cart = Cart::new();
        cart.add(isbn(A), u32::MAX - 1).unwrap();
        assert_eq!(cart.add(isbn(B), 2), Err(AddToCartError::TooManyCopies));
        assert_eq!(cart.add(isbn(A), 2), Err(AddToCartError::TooManyCopies));
        assert_eq!(summary(&cart), [(A.to_string(), u32::MAX - 1)]);
        cart.add(isbn(B), 1).unwrap();
        assert_eq!(cart.item_count(), u32::MAX);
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
        let err = cart.subtotal_cents(&catalog()).unwrap_err();
        assert_eq!(err, SubtotalError::UnknownIsbn(isbn(C)));
        assert_eq!(
            err.to_string(),
            format!("ISBN {C} in the cart is not in the catalog")
        );
    }

    #[test]
    fn subtotal_reports_first_unknown_isbn_in_line_order() {
        let mut cart = Cart::new();
        cart.add(isbn(C), 1).unwrap();
        cart.add(isbn(B), 1).unwrap();
        assert_eq!(
            cart.subtotal_cents(&Catalog::new()),
            Err(SubtotalError::UnknownIsbn(isbn(C)))
        );
    }

    #[test]
    fn subtotal_overflow_is_an_error() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(A), "Pricey", "X", u64::MAX / 2 + 1)
            .unwrap();
        catalog
            .add(isbn(B), "Also pricey", "Y", u64::MAX / 2 + 1)
            .unwrap();

        // price × quantity overflows on a single line.
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));

        // Each line fits, but their sum does not.
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Ok(u64::MAX / 2 + 1));
        cart.add(isbn(B), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));
    }
}
