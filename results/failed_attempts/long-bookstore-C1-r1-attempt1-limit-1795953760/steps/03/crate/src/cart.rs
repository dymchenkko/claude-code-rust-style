//! A customer's shopping cart.

use std::error::Error;
use std::fmt;

use crate::catalog::Catalog;
use crate::isbn::Isbn;

/// One line of a [`Cart`]: an ISBN and how many copies of it are wanted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CartLine {
    isbn: Isbn,
    // Invariant: always at least 1.
    quantity: u32,
}

impl CartLine {
    /// Returns the ISBN on this line.
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies on this line. Always at least 1.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// A shopping cart holding quantities of books, identified by ISBN.
///
/// The cart does not check ISBNs against a [`Catalog`] when they are added;
/// that happens when pricing the cart with [`Cart::subtotal_cents`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cart {
    // Invariants: each ISBN appears at most once, lines are in the order
    // their ISBNs were first added, and the quantities sum to at most
    // `u32::MAX`.
    lines: Vec<CartLine>,
}

impl Cart {
    /// Creates an empty cart.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of the book with `isbn`.
    ///
    /// If the ISBN is already in the cart its quantity is increased and the
    /// line keeps its position; otherwise a new line is appended. Adding zero
    /// copies does nothing.
    ///
    /// # Errors
    ///
    /// Returns [`CartError::QuantityOverflow`] if the total number of copies
    /// in the cart would exceed `u32::MAX`. The cart is left unchanged.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Cart, Isbn};
    ///
    /// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
    /// let mut cart = Cart::new();
    /// cart.add(isbn.clone(), 2).unwrap();
    /// cart.add(isbn, 1).unwrap();
    /// assert_eq!(cart.item_count(), 3);
    /// assert_eq!(cart.lines().len(), 1);
    /// ```
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), CartError> {
        if quantity == 0 {
            return Ok(());
        }
        if self.item_count().checked_add(quantity).is_none() {
            return Err(CartError::QuantityOverflow);
        }
        match self.lines.iter_mut().find(|line| line.isbn == isbn) {
            // Cannot overflow: this line's quantity is part of the total
            // checked above.
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
        Ok(())
    }

    /// Removes all copies of the book with `isbn`.
    ///
    /// Returns whether the ISBN was in the cart. If it is added again later,
    /// it goes at the end of [`Cart::lines`].
    pub fn remove(&mut self, isbn: &Isbn) -> bool {
        let len_before = self.lines.len();
        self.lines.retain(|line| line.isbn != *isbn);
        self.lines.len() != len_before
    }

    /// Returns the total number of copies in the cart, across all lines.
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: `add` keeps the total within `u32::MAX`.
        self.lines.iter().map(|line| line.quantity).sum()
    }

    /// Returns whether the cart holds no books.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns the cart's lines, in the order their ISBNs were first added.
    ///
    /// Each ISBN appears at most once, with a quantity of at least 1.
    pub fn lines(&self) -> &[CartLine] {
        &self.lines
    }

    /// Returns the total price of the cart in cents: the sum, over all lines,
    /// of the book's price in `catalog` times its quantity.
    ///
    /// An empty cart costs 0.
    ///
    /// # Errors
    ///
    /// - [`CartError::NotInCatalog`] if an ISBN in the cart is not in
    ///   `catalog`. If several are missing, the first in line order is
    ///   reported.
    /// - [`CartError::PriceOverflow`] if the total does not fit in a `u64`.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, CartError> {
        let mut total: u64 = 0;
        for line in &self.lines {
            let book = catalog
                .get(&line.isbn)
                .ok_or_else(|| CartError::NotInCatalog(line.isbn.clone()))?;
            total = book
                .price_cents()
                .checked_mul(u64::from(line.quantity))
                .and_then(|line_total| total.checked_add(line_total))
                .ok_or(CartError::PriceOverflow)?;
        }
        Ok(total)
    }
}

/// An error from modifying or pricing a [`Cart`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CartError {
    /// The cart holds this ISBN, but the catalog has no book with it.
    NotInCatalog(Isbn),
    /// The total number of copies in the cart would exceed `u32::MAX`.
    QuantityOverflow,
    /// The total price does not fit in a `u64` number of cents.
    PriceOverflow,
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInCatalog(isbn) => write!(f, "ISBN {isbn} is not in the catalog"),
            Self::QuantityOverflow => f.write_str("too many copies in cart"),
            Self::PriceOverflow => f.write_str("cart total is too large"),
        }
    }
}

impl Error for CartError {}

#[cfg(test)]
mod tests {
    use super::*;

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9780000000002";
    const ISBN_C: &str = "9791234567896";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    /// Returns the cart's lines as `(isbn, quantity)` pairs for easy
    /// comparison.
    fn line_pairs(cart: &Cart) -> Vec<(String, u32)> {
        cart.lines().iter().map(|line| (line.isbn().to_string(), line.quantity())).collect()
    }

    fn test_catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "Dune", "Frank Herbert", 1250).unwrap();
        catalog.add(isbn(ISBN_B), "Emma", "Jane Austen", 800).unwrap();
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
    fn add_creates_line() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        assert!(!cart.is_empty());
        assert_eq!(cart.item_count(), 2);
        assert_eq!(line_pairs(&cart), [(ISBN_A.to_string(), 2)]);
    }

    #[test]
    fn adding_same_isbn_increases_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn("978-0-306-40615-7"), 3).unwrap();
        assert_eq!(cart.item_count(), 5);
        assert_eq!(line_pairs(&cart), [(ISBN_A.to_string(), 5)]);
    }

    #[test]
    fn lines_are_in_first_added_order() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_C), 1).unwrap();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_B), 3).unwrap();
        // Re-adding does not move a line.
        cart.add(isbn(ISBN_C), 4).unwrap();
        assert_eq!(
            line_pairs(&cart),
            [(ISBN_C.to_string(), 5), (ISBN_A.to_string(), 2), (ISBN_B.to_string(), 3)]
        );
        assert_eq!(cart.item_count(), 10);
    }

    #[test]
    fn adding_zero_copies_does_nothing() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 0).unwrap();
        assert!(cart.is_empty());

        cart.add(isbn(ISBN_B), 1).unwrap();
        cart.add(isbn(ISBN_B), 0).unwrap();
        assert_eq!(line_pairs(&cart), [(ISBN_B.to_string(), 1)]);
    }

    #[test]
    fn remove_deletes_whole_line() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_B), 3).unwrap();

        assert!(cart.remove(&isbn(ISBN_A)));
        assert_eq!(line_pairs(&cart), [(ISBN_B.to_string(), 3)]);
        assert_eq!(cart.item_count(), 3);
    }

    #[test]
    fn remove_missing_isbn_returns_false() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        assert!(!cart.remove(&isbn(ISBN_B)));
        assert_eq!(line_pairs(&cart), [(ISBN_A.to_string(), 2)]);
    }

    #[test]
    fn readding_after_remove_goes_to_end() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_B), 3).unwrap();
        cart.remove(&isbn(ISBN_A));
        cart.add(isbn(ISBN_A), 1).unwrap();
        assert_eq!(line_pairs(&cart), [(ISBN_B.to_string(), 3), (ISBN_A.to_string(), 1)]);
    }

    #[test]
    fn add_rejects_total_quantity_overflow() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), u32::MAX - 1).unwrap();
        assert_eq!(cart.add(isbn(ISBN_B), 2), Err(CartError::QuantityOverflow));
        assert_eq!(cart.add(isbn(ISBN_A), 2), Err(CartError::QuantityOverflow));
        // The cart is unchanged by the failed adds.
        assert_eq!(line_pairs(&cart), [(ISBN_A.to_string(), u32::MAX - 1)]);

        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(cart.item_count(), u32::MAX);
    }

    #[test]
    fn subtotal_sums_price_times_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_B), 3).unwrap();
        assert_eq!(cart.subtotal_cents(&test_catalog()), Ok(2 * 1250 + 3 * 800));
    }

    #[test]
    fn subtotal_reports_missing_isbn() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_C), 1).unwrap();
        assert_eq!(
            cart.subtotal_cents(&test_catalog()),
            Err(CartError::NotInCatalog(isbn(ISBN_C)))
        );
    }

    #[test]
    fn subtotal_reports_first_missing_isbn_in_line_order() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_C), 1).unwrap();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        let catalog = Catalog::new();
        assert_eq!(cart.subtotal_cents(&catalog), Err(CartError::NotInCatalog(isbn(ISBN_C))));
    }

    #[test]
    fn subtotal_reports_price_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "Pricey", "Someone", u64::MAX / 2 + 1).unwrap();
        catalog.add(isbn(ISBN_B), "Also pricey", "Someone", u64::MAX / 2 + 1).unwrap();

        // Overflow within a single line.
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Err(CartError::PriceOverflow));

        // Overflow when summing lines.
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Err(CartError::PriceOverflow));
    }

    #[test]
    fn subtotal_handles_largest_valid_total() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "Pricey", "Someone", u64::MAX).unwrap();
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Ok(u64::MAX));
    }

    #[test]
    fn errors_have_messages() {
        assert_eq!(
            CartError::NotInCatalog(isbn(ISBN_A)).to_string(),
            "ISBN 9780306406157 is not in the catalog"
        );
        assert_eq!(CartError::QuantityOverflow.to_string(), "too many copies in cart");
        assert_eq!(CartError::PriceOverflow.to_string(), "cart total is too large");
    }
}
