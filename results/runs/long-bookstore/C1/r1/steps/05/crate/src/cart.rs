//! The shopping cart.

use std::error::Error;
use std::fmt;

use crate::catalog::Catalog;
use crate::isbn::Isbn;

/// One line of a [`Cart`]: an ISBN and how many copies of it are in the cart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CartLine {
    isbn: Isbn,
    quantity: u32,
}

impl CartLine {
    /// Returns the ISBN of this line.
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies on this line. Always at least 1.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// A shopping cart: ISBNs with quantities, kept in the order they were added.
///
/// A cart only records ISBNs; it does not check them against a [`Catalog`]
/// until [`Cart::subtotal_cents`] is called.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "A. Writer", 1999)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2)?;
/// assert_eq!(cart.item_count(), 2);
/// assert_eq!(cart.subtotal_cents(&catalog)?, 3998);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, Default)]
pub struct Cart {
    /// Lines in the order their ISBNs were first added. ISBNs are unique and
    /// every quantity is nonzero.
    lines: Vec<CartLine>,
}

impl Cart {
    /// Creates an empty cart.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn` to the cart.
    ///
    /// If `isbn` is already in the cart its quantity is increased and the line
    /// keeps its position; otherwise a new line is appended. Adding a quantity
    /// of 0 does nothing.
    ///
    /// # Errors
    ///
    /// Returns [`QuantityOverflowError`] if the cart's total number of copies
    /// (see [`Cart::item_count`]) would exceed `u32::MAX`. The cart is left
    /// unchanged in that case.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), QuantityOverflowError> {
        if quantity == 0 {
            return Ok(());
        }
        if self.item_count().checked_add(quantity).is_none() {
            return Err(QuantityOverflowError);
        }
        match self.lines.iter_mut().find(|line| line.isbn == isbn) {
            // Cannot overflow: the line's quantity is at most `item_count()`.
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
        Ok(())
    }

    /// Removes `isbn` from the cart entirely, whatever its quantity.
    ///
    /// Returns the quantity that was removed, or `None` if `isbn` was not in
    /// the cart. If the ISBN is added again later, it goes to the end of
    /// [`Cart::lines`].
    pub fn remove(&mut self, isbn: &Isbn) -> Option<u32> {
        let position = self.lines.iter().position(|line| &line.isbn == isbn)?;
        Some(self.lines.remove(position).quantity)
    }

    /// Returns the total number of copies in the cart, across all lines.
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: `add` keeps the total within `u32::MAX`.
        self.lines.iter().map(|line| line.quantity).sum()
    }

    /// Returns whether the cart has no lines.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns the cart's lines, in the order their ISBNs were first added.
    pub fn lines(&self) -> &[CartLine] {
        &self.lines
    }

    /// Returns the sum of price times quantity over all lines, using prices
    /// from `catalog`. An empty cart has a subtotal of 0.
    ///
    /// # Errors
    ///
    /// * [`SubtotalError::UnknownIsbn`] if a line's ISBN is not in `catalog`.
    ///   If several are missing, the one earliest in [`Cart::lines`] is
    ///   reported. This takes precedence over overflow.
    /// * [`SubtotalError::Overflow`] if the subtotal does not fit in a `u64`.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let mut prices = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            let book = catalog
                .get(&line.isbn)
                .ok_or_else(|| SubtotalError::UnknownIsbn(line.isbn.clone()))?;
            prices.push((book.price_cents(), line.quantity));
        }
        prices
            .into_iter()
            .try_fold(0u64, |total, (price, quantity)| {
                price
                    .checked_mul(u64::from(quantity))
                    .and_then(|line_total| total.checked_add(line_total))
            })
            .ok_or(SubtotalError::Overflow)
    }
}

/// Returned by [`Cart::add`] when the cart's total number of copies would
/// exceed `u32::MAX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuantityOverflowError;

impl fmt::Display for QuantityOverflowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cart would hold more than {} copies", u32::MAX)
    }
}

impl Error for QuantityOverflowError {}

/// The reason [`Cart::subtotal_cents`] failed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SubtotalError {
    /// The cart holds this ISBN, but the catalog has no book with it.
    UnknownIsbn(Isbn),
    /// The subtotal does not fit in a `u64` number of cents.
    Overflow,
}

impl fmt::Display for SubtotalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownIsbn(isbn) => {
                write!(f, "cart holds ISBN {isbn}, which is not in the catalog")
            }
            Self::Overflow => write!(f, "cart subtotal is too large"),
        }
    }
}

impl Error for SubtotalError {}

#[cfg(test)]
mod tests {
    use super::*;

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9781566199094";
    const ISBN_C: &str = "9780000000040";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    /// Returns the cart's lines as `(isbn, quantity)` pairs.
    fn contents(cart: &Cart) -> Vec<(String, u32)> {
        cart.lines()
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

    /// A catalog holding ISBN_A at 1999 cents and ISBN_B at 500 cents.
    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "Signals", "A. Writer", 1999)
            .unwrap();
        catalog
            .add(isbn(ISBN_B), "Noise", "B. Writer", 500)
            .unwrap();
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
        cart.add(isbn(ISBN_A), 3).unwrap();
        assert!(!cart.is_empty());
        assert_eq!(cart.item_count(), 3);
        assert_eq!(contents(&cart), pairs(&[(ISBN_A, 3)]));
    }

    #[test]
    fn adding_same_isbn_increases_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn("978-0-306-40615-7"), 5).unwrap();
        assert_eq!(cart.item_count(), 7);
        assert_eq!(contents(&cart), pairs(&[(ISBN_A, 7)]));
    }

    #[test]
    fn lines_keep_first_added_order() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_B), 1).unwrap();
        cart.add(isbn(ISBN_C), 1).unwrap();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 4).unwrap();
        assert_eq!(
            contents(&cart),
            pairs(&[(ISBN_B, 5), (ISBN_C, 1), (ISBN_A, 1)])
        );
        assert_eq!(cart.item_count(), 7);
    }

    #[test]
    fn adding_zero_does_nothing() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 0).unwrap();
        assert!(cart.is_empty());

        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_A), 0).unwrap();
        assert_eq!(contents(&cart), pairs(&[(ISBN_A, 2)]));
    }

    #[test]
    fn remove_drops_whole_line() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 3).unwrap();
        cart.add(isbn(ISBN_B), 2).unwrap();
        cart.add(isbn(ISBN_C), 1).unwrap();

        assert_eq!(cart.remove(&isbn(ISBN_B)), Some(2));
        assert_eq!(contents(&cart), pairs(&[(ISBN_A, 3), (ISBN_C, 1)]));
        assert_eq!(cart.item_count(), 4);
    }

    #[test]
    fn remove_missing_isbn_returns_none() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        assert_eq!(cart.remove(&isbn(ISBN_B)), None);
        assert_eq!(contents(&cart), pairs(&[(ISBN_A, 1)]));
    }

    #[test]
    fn re_adding_removed_isbn_goes_to_end() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 3).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        cart.remove(&isbn(ISBN_A));
        cart.add(isbn(ISBN_A), 1).unwrap();
        assert_eq!(contents(&cart), pairs(&[(ISBN_B, 1), (ISBN_A, 1)]));
    }

    #[test]
    fn add_rejects_total_quantity_overflow() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), u32::MAX - 1).unwrap();

        // Overflow via a different ISBN: the total is what is limited.
        assert_eq!(cart.add(isbn(ISBN_B), 2), Err(QuantityOverflowError));
        // Overflow via the same ISBN.
        assert_eq!(cart.add(isbn(ISBN_A), 2), Err(QuantityOverflowError));
        assert_eq!(contents(&cart), pairs(&[(ISBN_A, u32::MAX - 1)]));

        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(cart.item_count(), u32::MAX);
    }

    #[test]
    fn subtotal_sums_price_times_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_B), 3).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog()), Ok(2 * 1999 + 3 * 500));
    }

    #[test]
    fn subtotal_reflects_removal() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_B), 3).unwrap();
        cart.remove(&isbn(ISBN_A));
        assert_eq!(cart.subtotal_cents(&catalog()), Ok(1500));
    }

    #[test]
    fn subtotal_reports_unknown_isbn() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_C), 1).unwrap();
        assert_eq!(
            cart.subtotal_cents(&catalog()),
            Err(SubtotalError::UnknownIsbn(isbn(ISBN_C)))
        );
    }

    #[test]
    fn subtotal_reports_first_unknown_isbn_in_line_order() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_C), 1).unwrap();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(
            cart.subtotal_cents(&Catalog::new()),
            Err(SubtotalError::UnknownIsbn(isbn(ISBN_C)))
        );
    }

    #[test]
    fn subtotal_reports_overflow() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "Pricey", "A. Writer", u64::MAX)
            .unwrap();
        catalog.add(isbn(ISBN_B), "Cheap", "B. Writer", 1).unwrap();

        // Overflow within a single line.
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));

        // Overflow when summing lines.
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));

        // Exactly u64::MAX is fine.
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Ok(u64::MAX));
    }

    #[test]
    fn unknown_isbn_takes_precedence_over_overflow() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "Pricey", "A. Writer", u64::MAX)
            .unwrap();

        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_C), 1).unwrap();
        assert_eq!(
            cart.subtotal_cents(&catalog),
            Err(SubtotalError::UnknownIsbn(isbn(ISBN_C)))
        );
    }

    #[test]
    fn errors_have_messages() {
        assert_eq!(
            QuantityOverflowError.to_string(),
            "cart would hold more than 4294967295 copies"
        );
        assert_eq!(
            SubtotalError::UnknownIsbn(isbn(ISBN_C)).to_string(),
            "cart holds ISBN 9780000000040, which is not in the catalog"
        );
        assert_eq!(
            SubtotalError::Overflow.to_string(),
            "cart subtotal is too large"
        );
    }
}
