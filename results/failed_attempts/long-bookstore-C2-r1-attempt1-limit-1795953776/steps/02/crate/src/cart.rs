//! The shopping cart.

use std::backtrace::Backtrace;
use std::fmt;

use crate::{Catalog, Isbn};

/// One line of a [`Cart`]: an ISBN and how many copies of it are in the cart.
///
/// Obtained from [`Cart::lines`]. The quantity is always at least 1.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CartLine {
    isbn: Isbn,
    quantity: u32,
}

impl CartLine {
    /// Returns the ISBN of this line.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies on this line (always at least 1).
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// A shopping cart holding quantities of books identified by [`Isbn`].
///
/// The cart only records ISBNs and quantities; prices are looked up in a
/// [`Catalog`] when computing [`subtotal_cents`](Self::subtotal_cents).
/// Lines are kept in the order their ISBNs were first added.
///
/// The total number of copies in the cart never exceeds [`u32::MAX`], so
/// [`item_count`](Self::item_count) cannot overflow.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Title", "Author", 1_250)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2)?;
/// cart.add(isbn, 1)?;
///
/// assert_eq!(cart.item_count(), 3);
/// assert_eq!(cart.subtotal_cents(&catalog)?, 3_750);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cart {
    /// Invariants: ISBNs are unique, every quantity is >= 1, and the sum of
    /// all quantities fits in a `u32`.
    lines: Vec<CartLine>,
}

impl Cart {
    /// Creates an empty cart.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of the book with this ISBN.
    ///
    /// If the ISBN is already in the cart its quantity is increased and the
    /// line keeps its original position; otherwise a new line is appended.
    /// Adding a quantity of 0 does nothing.
    ///
    /// # Errors
    ///
    /// Returns a [`QuantityOverflowError`] if the cart's total number of
    /// copies would exceed [`u32::MAX`]. The cart is left unchanged.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), QuantityOverflowError> {
        if quantity == 0 {
            return Ok(());
        }
        if self.item_count().checked_add(quantity).is_none() {
            return Err(QuantityOverflowError::new(isbn, quantity));
        }
        // Cannot overflow: a single line is bounded by the total checked above.
        match self.lines.iter_mut().find(|line| line.isbn == isbn) {
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
        Ok(())
    }

    /// Removes the ISBN from the cart entirely, whatever its quantity.
    ///
    /// Returns the quantity that was removed, or `None` if the ISBN was not
    /// in the cart. The remaining lines keep their order.
    pub fn remove(&mut self, isbn: &Isbn) -> Option<u32> {
        let index = self.lines.iter().position(|line| &line.isbn == isbn)?;
        Some(self.lines.remove(index).quantity)
    }

    /// Returns the number of copies of this ISBN in the cart (0 if absent).
    #[must_use]
    pub fn quantity(&self, isbn: &Isbn) -> u32 {
        self.lines
            .iter()
            .find(|line| &line.isbn == isbn)
            .map_or(0, |line| line.quantity)
    }

    /// Returns the total number of copies in the cart, across all lines.
    #[must_use]
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: `add` keeps the total within `u32`.
        self.lines.iter().map(|line| line.quantity).sum()
    }

    /// Returns `true` if the cart holds no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns the cart's lines in the order their ISBNs were first added.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Cart, Isbn};
    ///
    /// let a = Isbn::parse("9781861972712")?;
    /// let b = Isbn::parse("9780306406157")?;
    /// let mut cart = Cart::new();
    /// cart.add(a.clone(), 1)?;
    /// cart.add(b.clone(), 2)?;
    /// cart.add(a.clone(), 3)?;
    ///
    /// let lines: Vec<_> = cart.lines().map(|l| (l.isbn().clone(), l.quantity())).collect();
    /// assert_eq!(lines, [(a, 4), (b, 2)]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &CartLine> + DoubleEndedIterator {
        self.lines.iter()
    }

    /// Returns the sum of price times quantity over all lines, in cents,
    /// using prices from `catalog`.
    ///
    /// An empty cart has a subtotal of 0.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`]:
    ///
    /// - for which [`is_unknown_isbn`](SubtotalError::is_unknown_isbn) is
    ///   `true` if an ISBN in the cart is not in `catalog`. The first such
    ///   ISBN, in line order, is available via [`SubtotalError::isbn`]. This
    ///   is checked before any arithmetic.
    /// - for which [`is_overflow`](SubtotalError::is_overflow) is `true` if
    ///   the subtotal does not fit in a `u64`.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let mut prices = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            let book = catalog.get(&line.isbn).ok_or_else(|| {
                SubtotalError::new(SubtotalErrorKind::UnknownIsbn(line.isbn.clone()))
            })?;
            prices.push(book.price_cents());
        }

        self.lines
            .iter()
            .zip(prices)
            .try_fold(0_u64, |total, (line, price)| {
                price
                    .checked_mul(u64::from(line.quantity))
                    .and_then(|line_total| total.checked_add(line_total))
            })
            .ok_or_else(|| SubtotalError::new(SubtotalErrorKind::Overflow))
    }
}

/// The error returned by [`Cart::add`] when the cart's total number of copies
/// would exceed [`u32::MAX`].
#[derive(Debug)]
pub struct QuantityOverflowError {
    isbn: Isbn,
    quantity: u32,
    backtrace: Backtrace,
}

impl QuantityOverflowError {
    fn new(isbn: Isbn, quantity: u32) -> Self {
        Self {
            isbn,
            quantity,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the ISBN that was being added.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the quantity that was being added.
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`; see [`Backtrace::capture`].
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for QuantityOverflowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot add {} copies of ISBN {}: cart would exceed {} items",
            self.quantity,
            self.isbn,
            u32::MAX
        )
    }
}

impl std::error::Error for QuantityOverflowError {}

/// The error returned by [`Cart::subtotal_cents`].
///
/// Use [`is_unknown_isbn`](Self::is_unknown_isbn) and
/// [`is_overflow`](Self::is_overflow) to find out what went wrong, and
/// [`isbn`](Self::isbn) to find out which ISBN was missing from the catalog.
#[derive(Debug)]
pub struct SubtotalError {
    kind: SubtotalErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SubtotalErrorKind {
    UnknownIsbn(Isbn),
    Overflow,
}

impl SubtotalError {
    fn new(kind: SubtotalErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the cart held an ISBN that is not in the catalog.
    #[must_use]
    pub fn is_unknown_isbn(&self) -> bool {
        matches!(self.kind, SubtotalErrorKind::UnknownIsbn(_))
    }

    /// Returns `true` if the subtotal does not fit in a `u64`.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        matches!(self.kind, SubtotalErrorKind::Overflow)
    }

    /// Returns the ISBN that is not in the catalog, if that is what went wrong.
    #[must_use]
    pub fn isbn(&self) -> Option<&Isbn> {
        match &self.kind {
            SubtotalErrorKind::UnknownIsbn(isbn) => Some(isbn),
            SubtotalErrorKind::Overflow => None,
        }
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`; see [`Backtrace::capture`].
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for SubtotalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            SubtotalErrorKind::UnknownIsbn(isbn) => {
                write!(f, "cart contains ISBN {isbn}, which is not in the catalog")
            }
            SubtotalErrorKind::Overflow => f.write_str("cart subtotal overflows u64 cents"),
        }
    }
}

impl std::error::Error for SubtotalError {}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "9780306406157";
    const B: &str = "9781861972712";
    const C: &str = "9783161484100";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Alpha", "Ann", 1_000).unwrap();
        catalog.add(isbn(B), "Beta", "Bob", 250).unwrap();
        catalog.add(isbn(C), "Gamma", "Cy", 0).unwrap();
        catalog
    }

    fn lines(cart: &Cart) -> Vec<(String, u32)> {
        cart.lines()
            .map(|l| (l.isbn().to_string(), l.quantity()))
            .collect()
    }

    #[test]
    fn new_cart_is_empty() {
        let cart = Cart::new();
        assert!(cart.is_empty());
        assert_eq!(cart.item_count(), 0);
        assert_eq!(cart.lines().len(), 0);
        assert_eq!(cart.quantity(&isbn(A)), 0);
        assert_eq!(cart.subtotal_cents(&catalog()).unwrap(), 0);
        assert_eq!(cart.subtotal_cents(&Catalog::new()).unwrap(), 0);
    }

    #[test]
    fn add_accumulates_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn("978-0-306-40615-7"), 3).unwrap();
        assert_eq!(cart.quantity(&isbn(A)), 5);
        assert_eq!(cart.item_count(), 5);
        assert_eq!(lines(&cart), [(A.to_owned(), 5)]);
    }

    #[test]
    fn add_zero_is_noop() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 0).unwrap();
        assert!(cart.is_empty());

        cart.add(isbn(B), 1).unwrap();
        cart.add(isbn(B), 0).unwrap();
        assert_eq!(lines(&cart), [(B.to_owned(), 1)]);
    }

    #[test]
    fn lines_are_in_first_added_order() {
        let mut cart = Cart::new();
        cart.add(isbn(C), 1).unwrap();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 3).unwrap();
        cart.add(isbn(C), 4).unwrap();
        assert_eq!(
            lines(&cart),
            [(C.to_owned(), 5), (A.to_owned(), 2), (B.to_owned(), 3)]
        );
        assert_eq!(cart.item_count(), 10);
    }

    #[test]
    fn remove_drops_whole_line_and_keeps_order() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(B), 7).unwrap();
        cart.add(isbn(C), 2).unwrap();

        assert_eq!(cart.remove(&isbn(B)), Some(7));
        assert_eq!(lines(&cart), [(A.to_owned(), 1), (C.to_owned(), 2)]);
        assert_eq!(cart.item_count(), 3);
        assert_eq!(cart.quantity(&isbn(B)), 0);

        assert_eq!(cart.remove(&isbn(B)), None);
        assert_eq!(cart.item_count(), 3);
    }

    #[test]
    fn re_adding_after_remove_goes_to_end() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(B), 1).unwrap();
        cart.remove(&isbn(A));
        cart.add(isbn(A), 4).unwrap();
        assert_eq!(lines(&cart), [(B.to_owned(), 1), (A.to_owned(), 4)]);
    }

    #[test]
    fn subtotal_sums_price_times_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap(); // 2 * 1000
        cart.add(isbn(B), 3).unwrap(); // 3 * 250
        cart.add(isbn(C), 9).unwrap(); // 9 * 0
        assert_eq!(cart.subtotal_cents(&catalog()).unwrap(), 2_750);
    }

    #[test]
    fn subtotal_reports_unknown_isbn() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Alpha", "Ann", 100).unwrap();

        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(C), 1).unwrap();
        cart.add(isbn(B), 1).unwrap();

        let err = cart.subtotal_cents(&catalog).unwrap_err();
        assert!(err.is_unknown_isbn());
        assert!(!err.is_overflow());
        // First missing ISBN in line order.
        assert_eq!(err.isbn(), Some(&isbn(C)));
        assert_eq!(
            err.to_string(),
            "cart contains ISBN 9783161484100, which is not in the catalog"
        );
    }

    #[test]
    fn unknown_isbn_takes_precedence_over_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Pricey", "Ann", u64::MAX).unwrap();

        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 1).unwrap();

        let err = cart.subtotal_cents(&catalog).unwrap_err();
        assert!(err.is_unknown_isbn());
        assert_eq!(err.isbn(), Some(&isbn(B)));
    }

    #[test]
    fn subtotal_reports_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Pricey", "Ann", u64::MAX).unwrap();
        catalog
            .add(isbn(B), "Half", "Bob", u64::MAX / 2 + 1)
            .unwrap();

        // Overflow in multiplication.
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        let err = cart.subtotal_cents(&catalog).unwrap_err();
        assert!(err.is_overflow());
        assert!(!err.is_unknown_isbn());
        assert_eq!(err.isbn(), None);

        // Overflow in addition.
        let mut cart = Cart::new();
        cart.add(isbn(B), 1).unwrap();
        cart.add(isbn(A), 1).unwrap();
        assert!(cart.subtotal_cents(&catalog).unwrap_err().is_overflow());

        // Exactly u64::MAX is fine.
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog).unwrap(), u64::MAX);
    }

    #[test]
    fn add_rejects_total_quantity_overflow() {
        let mut cart = Cart::new();
        cart.add(isbn(A), u32::MAX - 1).unwrap();

        // Different ISBN: the per-cart total is what matters.
        let err = cart.add(isbn(B), 2).unwrap_err();
        assert_eq!(err.isbn(), &isbn(B));
        assert_eq!(err.quantity(), 2);
        assert_eq!(lines(&cart), [(A.to_owned(), u32::MAX - 1)]);

        // Same ISBN.
        assert!(cart.add(isbn(A), 2).is_err());
        assert_eq!(cart.item_count(), u32::MAX - 1);

        // Filling exactly to u32::MAX is allowed.
        cart.add(isbn(B), 1).unwrap();
        assert_eq!(cart.item_count(), u32::MAX);
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Cart>();
        assert_send_sync::<CartLine>();
        assert_send_sync::<QuantityOverflowError>();
        assert_send_sync::<SubtotalError>();
    }
}
