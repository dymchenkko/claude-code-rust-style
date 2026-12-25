//! A shopping cart of ISBNs and quantities.

use std::error::Error;
use std::fmt;

use crate::{Catalog, Isbn};

/// One ISBN in a [`Cart`] together with how many copies are wanted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CartLine {
    isbn: Isbn,
    quantity: u32,
}

impl CartLine {
    /// Returns the line's ISBN.
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies. Always at least 1.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// A shopping cart.
///
/// A cart only records ISBNs and quantities; prices come from a [`Catalog`]
/// when the subtotal is computed. Each ISBN appears in at most one line, and
/// the total number of copies never exceeds `u32::MAX`.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "A Title", "An Author", 1999).unwrap();
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2).unwrap();
/// cart.add(isbn, 1).unwrap();
/// assert_eq!(cart.item_count(), 3);
/// assert_eq!(cart.subtotal_cents(&catalog), Ok(5997));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cart {
    // Kept in first-added order. Carts are small, so linear lookup is fine.
    lines: Vec<CartLine>,
}

impl Cart {
    /// Creates an empty cart.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn`.
    ///
    /// If `isbn` is already in the cart its quantity is increased and the line
    /// keeps its position; otherwise a new line is appended. Adding a quantity
    /// of 0 does nothing.
    ///
    /// # Errors
    ///
    /// Returns [`QuantityOverflowError`] if the cart's total number of copies
    /// would exceed `u32::MAX`. The cart is left unchanged in that case.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), QuantityOverflowError> {
        if quantity == 0 {
            return Ok(());
        }
        if self.item_count().checked_add(quantity).is_none() {
            return Err(QuantityOverflowError);
        }
        match self.lines.iter_mut().find(|line| line.isbn == isbn) {
            // Cannot overflow: the line's quantity is at most the total.
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
        Ok(())
    }

    /// Removes `isbn` from the cart entirely, preserving the order of the
    /// remaining lines.
    ///
    /// Returns the quantity that was removed, or `None` if `isbn` was not in
    /// the cart. If `isbn` is added again later it goes to the end.
    pub fn remove(&mut self, isbn: &Isbn) -> Option<u32> {
        let index = self.lines.iter().position(|line| &line.isbn == isbn)?;
        Some(self.lines.remove(index).quantity)
    }

    /// Returns the total number of copies across all lines.
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: `add` keeps the total within `u32`.
        self.lines.iter().map(|line| line.quantity).sum()
    }

    /// Returns the cart's lines in the order their ISBNs were first added.
    pub fn lines(&self) -> &[CartLine] {
        &self.lines
    }

    /// Returns the sum of price times quantity over all lines, using prices
    /// from `catalog`. An empty cart has a subtotal of 0.
    ///
    /// # Errors
    ///
    /// * [`SubtotalError::UnknownIsbn`] if a line's ISBN is not in `catalog`.
    ///   If several are missing, the first in line order is reported.
    /// * [`SubtotalError::Overflow`] if the total does not fit in a `u64`.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let mut total: u64 = 0;
        for line in &self.lines {
            let book = catalog
                .get(&line.isbn)
                .ok_or_else(|| SubtotalError::UnknownIsbn(line.isbn.clone()))?;
            total = book
                .price_cents()
                .checked_mul(u64::from(line.quantity))
                .and_then(|line_total| total.checked_add(line_total))
                .ok_or(SubtotalError::Overflow)?;
        }
        Ok(total)
    }
}

/// Error returned by [`Cart::add`] when the cart's total number of copies
/// would exceed `u32::MAX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuantityOverflowError;

impl fmt::Display for QuantityOverflowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cart quantity would exceed {}", u32::MAX)
    }
}

impl Error for QuantityOverflowError {}

/// The reason [`Cart::subtotal_cents`] failed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SubtotalError {
    /// The cart holds an ISBN that is not in the catalog.
    UnknownIsbn(Isbn),
    /// The subtotal does not fit in a `u64`.
    Overflow,
}

impl fmt::Display for SubtotalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownIsbn(isbn) => write!(f, "ISBN {isbn} is not in the catalog"),
            Self::Overflow => write!(f, "cart subtotal overflowed"),
        }
    }
}

impl Error for SubtotalError {}

#[cfg(test)]
mod tests {
    use super::*;

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9783161484100";
    const ISBN_C: &str = "9781861972712";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn summary(cart: &Cart) -> Vec<(String, u32)> {
        cart.lines()
            .iter()
            .map(|line| (line.isbn().to_string(), line.quantity()))
            .collect()
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Alice", 1000).unwrap();
        catalog.add(isbn(ISBN_B), "B", "Bob", 250).unwrap();
        catalog
    }

    #[test]
    fn new_cart_is_empty() {
        let cart = Cart::new();
        assert_eq!(cart.item_count(), 0);
        assert!(cart.lines().is_empty());
        assert_eq!(cart.subtotal_cents(&Catalog::new()), Ok(0));
    }

    #[test]
    fn add_merges_same_isbn_and_keeps_first_added_order() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_B), 1).unwrap();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn("978-3-16-148410-0"), 4).unwrap();

        assert_eq!(
            summary(&cart),
            [(ISBN_B.to_string(), 5), (ISBN_A.to_string(), 2)]
        );
        assert_eq!(cart.item_count(), 7);
    }

    #[test]
    fn add_zero_does_nothing() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 0).unwrap();
        assert!(cart.lines().is_empty());
    }

    #[test]
    fn add_rejects_total_overflow_and_leaves_cart_unchanged() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), u32::MAX - 1).unwrap();
        assert_eq!(cart.add(isbn(ISBN_B), 2), Err(QuantityOverflowError));
        assert_eq!(cart.add(isbn(ISBN_A), 2), Err(QuantityOverflowError));
        assert_eq!(summary(&cart), [(ISBN_A.to_string(), u32::MAX - 1)]);

        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(cart.item_count(), u32::MAX);
    }

    #[test]
    fn remove_deletes_whole_line_and_preserves_order() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 3).unwrap();
        cart.add(isbn(ISBN_C), 2).unwrap();

        assert_eq!(cart.remove(&isbn(ISBN_B)), Some(3));
        assert_eq!(
            summary(&cart),
            [(ISBN_A.to_string(), 1), (ISBN_C.to_string(), 2)]
        );
        assert_eq!(cart.item_count(), 3);
        assert_eq!(cart.remove(&isbn(ISBN_B)), None);
    }

    #[test]
    fn re_adding_after_remove_goes_to_end() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        cart.remove(&isbn(ISBN_A));
        cart.add(isbn(ISBN_A), 5).unwrap();
        assert_eq!(
            summary(&cart),
            [(ISBN_B.to_string(), 1), (ISBN_A.to_string(), 5)]
        );
    }

    #[test]
    fn subtotal_multiplies_price_by_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_B), 3).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog()), Ok(2 * 1000 + 3 * 250));
    }

    #[test]
    fn subtotal_reports_unknown_isbn() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_C), 1).unwrap();
        let err = cart.subtotal_cents(&catalog()).unwrap_err();
        assert_eq!(err, SubtotalError::UnknownIsbn(isbn(ISBN_C)));
        assert_eq!(
            err.to_string(),
            format!("ISBN {ISBN_C} is not in the catalog")
        );
    }

    #[test]
    fn subtotal_reports_first_unknown_isbn_in_line_order() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_C), 1).unwrap();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn("9790000000001"), 1).unwrap();
        assert_eq!(
            cart.subtotal_cents(&catalog()),
            Err(SubtotalError::UnknownIsbn(isbn(ISBN_C)))
        );
    }

    #[test]
    fn subtotal_reports_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Alice", u64::MAX).unwrap();
        catalog.add(isbn(ISBN_B), "B", "Bob", 1).unwrap();

        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));

        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));
    }
}
