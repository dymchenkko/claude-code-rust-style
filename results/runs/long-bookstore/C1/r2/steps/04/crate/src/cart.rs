//! A shopping cart holding quantities of books by ISBN.

use std::error::Error;
use std::fmt;

use crate::catalog::Catalog;
use crate::isbn::Isbn;

/// One ISBN in a [`Cart`] and the number of copies of it.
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

/// A shopping cart.
///
/// The cart records ISBNs and quantities only; prices are looked up in a
/// [`Catalog`] when computing the subtotal. Lines are kept in the order their
/// ISBNs were first added.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Title", "Author", 1000).unwrap();
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2).unwrap();
/// cart.add(isbn, 1).unwrap();
///
/// assert_eq!(cart.item_count(), 3);
/// assert_eq!(cart.subtotal_cents(&catalog), Ok(3000));
/// ```
#[derive(Clone, Debug, Default)]
pub struct Cart {
    lines: Vec<CartLine>,
    item_count: u32,
}

impl Cart {
    /// Creates an empty cart.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn` to the cart.
    ///
    /// If `isbn` is already in the cart its quantity is increased and its
    /// position is unchanged; otherwise a new line is appended. Adding zero
    /// copies does nothing and does not create a line.
    ///
    /// # Errors
    ///
    /// Returns [`AddToCartError::TooManyItems`] if the total number of copies
    /// in the cart would exceed `u32::MAX`. The cart is left unchanged.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), AddToCartError> {
        if quantity == 0 {
            return Ok(());
        }
        let new_item_count = self
            .item_count
            .checked_add(quantity)
            .ok_or(AddToCartError::TooManyItems)?;

        // Each line's quantity is at most the total, so it cannot overflow.
        match self.lines.iter_mut().find(|line| line.isbn == isbn) {
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
        self.item_count = new_item_count;
        Ok(())
    }

    /// Removes `isbn` from the cart entirely, whatever its quantity.
    ///
    /// The remaining lines keep their order. Returns whether `isbn` was in
    /// the cart.
    pub fn remove(&mut self, isbn: &Isbn) -> bool {
        let Some(index) = self.lines.iter().position(|line| &line.isbn == isbn) else {
            return false;
        };
        let line = self.lines.remove(index);
        self.item_count -= line.quantity;
        true
    }

    /// Returns the total number of copies across all lines.
    pub fn item_count(&self) -> u32 {
        self.item_count
    }

    /// Returns the lines of the cart in the order their ISBNs were first
    /// added.
    ///
    /// An ISBN that is removed and then added again goes to the end.
    pub fn lines(&self) -> &[CartLine] {
        &self.lines
    }

    /// Returns the sum of price times quantity over all lines, in cents,
    /// using prices from `catalog`.
    ///
    /// An empty cart has a subtotal of 0.
    ///
    /// # Errors
    ///
    /// - [`SubtotalError::UnknownIsbn`] if a line's ISBN is not in `catalog`.
    ///   If several are missing, the first in line order is reported.
    /// - [`SubtotalError::Overflow`] if the subtotal does not fit in a `u64`.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let mut subtotal: u64 = 0;
        let mut overflowed = false;
        for line in &self.lines {
            let book = catalog
                .get(&line.isbn)
                .ok_or_else(|| SubtotalError::UnknownIsbn(line.isbn.clone()))?;
            // Keep scanning after an overflow so a missing ISBN, which the
            // caller can act on, takes precedence.
            match book
                .price_cents()
                .checked_mul(u64::from(line.quantity))
                .and_then(|line_total| subtotal.checked_add(line_total))
            {
                Some(new_subtotal) => subtotal = new_subtotal,
                None => overflowed = true,
            }
        }
        if overflowed {
            return Err(SubtotalError::Overflow);
        }
        Ok(subtotal)
    }
}

/// The reason copies could not be added to a [`Cart`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddToCartError {
    /// The total number of copies in the cart would exceed `u32::MAX`.
    TooManyItems,
}

impl fmt::Display for AddToCartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyItems => f.write_str("cart cannot hold more than u32::MAX copies"),
        }
    }
}

impl Error for AddToCartError {}

/// The reason a [`Cart`] subtotal could not be computed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubtotalError {
    /// The cart holds this ISBN, but the catalog does not.
    UnknownIsbn(Isbn),
    /// The subtotal does not fit in a `u64` number of cents.
    Overflow,
}

impl fmt::Display for SubtotalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownIsbn(isbn) => write!(f, "ISBN {isbn} in cart is not in the catalog"),
            Self::Overflow => f.write_str("cart subtotal overflows u64 cents"),
        }
    }
}

impl Error for SubtotalError {}

#[cfg(test)]
mod tests {
    use super::*;

    const ISBN_A: &str = "978-0-306-40615-7";
    const ISBN_B: &str = "978-3-16-148410-0";
    const ISBN_C: &str = "979-10-90636-07-1";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    /// Returns the cart's lines as `(isbn, quantity)` pairs.
    fn line_pairs(cart: &Cart) -> Vec<(String, u32)> {
        cart.lines()
            .iter()
            .map(|line| (line.isbn().to_string(), line.quantity()))
            .collect()
    }

    fn catalog_with_prices(prices: &[(&str, u64)]) -> Catalog {
        let mut catalog = Catalog::new();
        for &(text, price_cents) in prices {
            catalog
                .add(isbn(text), "Title", "Author", price_cents)
                .unwrap();
        }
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
    fn add_creates_line_with_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 3).unwrap();
        assert_eq!(line_pairs(&cart), [("9780306406157".to_string(), 3)]);
        assert_eq!(cart.item_count(), 3);
    }

    #[test]
    fn add_same_isbn_increases_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        // Different hyphenation is still the same ISBN.
        cart.add(isbn("9780306406157"), 5).unwrap();
        assert_eq!(line_pairs(&cart), [("9780306406157".to_string(), 7)]);
        assert_eq!(cart.item_count(), 7);
    }

    #[test]
    fn add_zero_does_nothing() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 0).unwrap();
        assert!(cart.lines().is_empty());

        cart.add(isbn(ISBN_B), 2).unwrap();
        cart.add(isbn(ISBN_B), 0).unwrap();
        assert_eq!(line_pairs(&cart), [("9783161484100".to_string(), 2)]);
    }

    #[test]
    fn lines_keep_first_added_order() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_C), 1).unwrap();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        cart.add(isbn(ISBN_C), 4).unwrap();
        assert_eq!(
            line_pairs(&cart),
            [
                ("9791090636071".to_string(), 5),
                ("9780306406157".to_string(), 1),
                ("9783161484100".to_string(), 1),
            ]
        );
        assert_eq!(cart.item_count(), 7);
    }

    #[test]
    fn remove_deletes_whole_line_and_keeps_order() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 4).unwrap();
        cart.add(isbn(ISBN_C), 2).unwrap();

        assert!(cart.remove(&isbn(ISBN_B)));
        assert_eq!(
            line_pairs(&cart),
            [
                ("9780306406157".to_string(), 1),
                ("9791090636071".to_string(), 2),
            ]
        );
        assert_eq!(cart.item_count(), 3);
    }

    #[test]
    fn remove_missing_isbn_returns_false() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        assert!(!cart.remove(&isbn(ISBN_B)));
        assert_eq!(cart.item_count(), 1);
    }

    #[test]
    fn readding_after_remove_goes_to_end() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 3).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        cart.remove(&isbn(ISBN_A));
        cart.add(isbn(ISBN_A), 2).unwrap();
        assert_eq!(
            line_pairs(&cart),
            [
                ("9783161484100".to_string(), 1),
                ("9780306406157".to_string(), 2),
            ]
        );
    }

    #[test]
    fn add_rejects_total_overflow_and_leaves_cart_unchanged() {
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), u32::MAX - 1).unwrap();
        assert_eq!(cart.add(isbn(ISBN_B), 2), Err(AddToCartError::TooManyItems));
        assert_eq!(cart.add(isbn(ISBN_A), 2), Err(AddToCartError::TooManyItems));
        assert_eq!(
            line_pairs(&cart),
            [("9780306406157".to_string(), u32::MAX - 1)]
        );

        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(cart.item_count(), u32::MAX);
    }

    #[test]
    fn subtotal_sums_price_times_quantity() {
        let catalog = catalog_with_prices(&[(ISBN_A, 1250), (ISBN_B, 799), (ISBN_C, 0)]);
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_B), 3).unwrap();
        cart.add(isbn(ISBN_C), 10).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Ok(2 * 1250 + 3 * 799));
    }

    #[test]
    fn subtotal_reports_unknown_isbn() {
        let catalog = catalog_with_prices(&[(ISBN_A, 1250)]);
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(
            cart.subtotal_cents(&catalog),
            Err(SubtotalError::UnknownIsbn(isbn(ISBN_B)))
        );
    }

    #[test]
    fn subtotal_reports_first_unknown_isbn_in_line_order() {
        let catalog = catalog_with_prices(&[(ISBN_A, 1250)]);
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_C), 1).unwrap();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(
            cart.subtotal_cents(&catalog),
            Err(SubtotalError::UnknownIsbn(isbn(ISBN_C)))
        );
    }

    #[test]
    fn subtotal_reports_overflow() {
        let catalog = catalog_with_prices(&[(ISBN_A, u64::MAX), (ISBN_B, u64::MAX)]);

        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));

        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 1).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));
    }

    #[test]
    fn subtotal_prefers_unknown_isbn_over_overflow() {
        let catalog = catalog_with_prices(&[(ISBN_A, u64::MAX)]);
        let mut cart = Cart::new();
        cart.add(isbn(ISBN_A), 2).unwrap();
        cart.add(isbn(ISBN_B), 1).unwrap();
        assert_eq!(
            cart.subtotal_cents(&catalog),
            Err(SubtotalError::UnknownIsbn(isbn(ISBN_B)))
        );
    }

    #[test]
    fn errors_have_readable_messages() {
        assert_eq!(
            SubtotalError::UnknownIsbn(isbn(ISBN_A)).to_string(),
            "ISBN 9780306406157 in cart is not in the catalog"
        );
        assert_eq!(
            SubtotalError::Overflow.to_string(),
            "cart subtotal overflows u64 cents"
        );
        assert_eq!(
            AddToCartError::TooManyItems.to_string(),
            "cart cannot hold more than u32::MAX copies"
        );
    }
}
