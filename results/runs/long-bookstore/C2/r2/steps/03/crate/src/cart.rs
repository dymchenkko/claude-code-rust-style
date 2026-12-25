//! The shopping cart.

use std::backtrace::Backtrace;
use std::fmt;

use crate::{Catalog, Isbn};

/// One line of a [`Cart`]: an ISBN and how many copies of it are in the cart.
///
/// The quantity of a line in a cart is always at least 1.
#[derive(Debug, Clone, PartialEq, Eq)]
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

    /// Returns the number of copies on this line. Always at least 1.
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// A shopping cart holding quantities of books, identified by ISBN.
///
/// A cart does not know about prices or whether its ISBNs exist; it is priced
/// against a [`Catalog`] with [`subtotal_cents`](Self::subtotal_cents).
///
/// The total number of copies in a cart never exceeds [`u32::MAX`], so
/// [`item_count`](Self::item_count) cannot overflow.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signal Processing", "A. Author", 1_250)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2)?;
/// cart.add(isbn, 1)?;
///
/// assert_eq!(cart.item_count(), 3);
/// assert_eq!(cart.subtotal_cents(&catalog)?, 3_750);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct Cart {
    lines: Vec<CartLine>,
    item_count: u32,
}

impl Cart {
    /// Creates an empty cart.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of the book with the given ISBN.
    ///
    /// If the ISBN is already in the cart its quantity is increased; otherwise
    /// a new line is appended. Adding a quantity of 0 does nothing.
    ///
    /// The ISBN is not checked against any catalog here; unknown ISBNs are
    /// reported by [`subtotal_cents`](Self::subtotal_cents).
    ///
    /// # Errors
    ///
    /// Returns a [`QuantityOverflowError`] if the cart would then hold more
    /// than [`u32::MAX`] copies in total. The cart is left unchanged in that
    /// case.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Cart, Isbn};
    ///
    /// let isbn = Isbn::parse("9780306406157")?;
    /// let mut cart = Cart::new();
    /// cart.add(isbn.clone(), 1)?;
    /// cart.add(isbn, 4)?;
    ///
    /// let line = cart.lines().next().unwrap();
    /// assert_eq!(line.quantity(), 5);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), QuantityOverflowError> {
        if quantity == 0 {
            return Ok(());
        }
        // Every line's quantity is at most the total, so if the total does not
        // overflow, neither does the line.
        let Some(new_count) = self.item_count.checked_add(quantity) else {
            return Err(QuantityOverflowError::new(isbn, quantity));
        };
        if let Some(line) = self.lines.iter_mut().find(|l| l.isbn == isbn) {
            line.quantity += quantity;
        } else {
            self.lines.push(CartLine { isbn, quantity });
        }
        self.item_count = new_count;
        Ok(())
    }

    /// Removes the ISBN from the cart entirely, whatever its quantity.
    ///
    /// Returns the quantity that was removed, or `None` if the ISBN was not
    /// in the cart. If the ISBN is added again later, it goes to the end of
    /// [`lines`](Self::lines).
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Cart, Isbn};
    ///
    /// let isbn = Isbn::parse("9780306406157")?;
    /// let mut cart = Cart::new();
    /// cart.add(isbn.clone(), 3)?;
    ///
    /// assert_eq!(cart.remove(&isbn), Some(3));
    /// assert_eq!(cart.remove(&isbn), None);
    /// assert!(cart.is_empty());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn remove(&mut self, isbn: &Isbn) -> Option<u32> {
        let index = self.lines.iter().position(|l| &l.isbn == isbn)?;
        let line = self.lines.remove(index);
        self.item_count -= line.quantity;
        Some(line.quantity)
    }

    /// Returns the total number of copies in the cart, across all lines.
    #[must_use]
    pub fn item_count(&self) -> u32 {
        self.item_count
    }

    /// Returns `true` if the cart holds no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns the cart's lines, one per distinct ISBN, in the order the ISBNs
    /// were first added.
    pub fn lines(&self) -> impl Iterator<Item = &CartLine> {
        self.lines.iter()
    }

    /// Returns the sum of price times quantity over all lines, in cents,
    /// using prices from `catalog`. An empty cart costs 0.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if:
    ///
    /// - an ISBN in the cart is not in the catalog; [`SubtotalError::unknown_isbn`]
    ///   tells you which (the first such line, in [`lines`](Self::lines) order), or
    /// - the subtotal does not fit in a `u64` ([`SubtotalError::is_overflow`]).
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Cart, Catalog, Isbn};
    ///
    /// let missing = Isbn::parse("9780306406157")?;
    /// let mut cart = Cart::new();
    /// cart.add(missing.clone(), 1)?;
    ///
    /// let err = cart.subtotal_cents(&Catalog::new()).unwrap_err();
    /// assert_eq!(err.unknown_isbn(), Some(&missing));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        // Report unknown ISBNs in preference to overflow, regardless of order.
        let prices = self
            .lines
            .iter()
            .map(|line| {
                catalog
                    .get(&line.isbn)
                    .map(|book| (book.price_cents(), line.quantity))
                    .ok_or_else(|| {
                        SubtotalError::new(SubtotalErrorKind::UnknownIsbn(line.isbn.clone()))
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;

        prices
            .into_iter()
            .try_fold(0_u64, |total, (price, quantity)| {
                price
                    .checked_mul(u64::from(quantity))
                    .and_then(|line_total| total.checked_add(line_total))
            })
            .ok_or_else(|| SubtotalError::new(SubtotalErrorKind::Overflow))
    }
}

/// An error returned by [`Cart::add`] when the cart would hold more than
/// [`u32::MAX`] copies in total.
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

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for QuantityOverflowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot add {} copies of ISBN {}: cart would exceed {} copies",
            self.quantity,
            self.isbn,
            u32::MAX
        )
    }
}

impl std::error::Error for QuantityOverflowError {}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SubtotalErrorKind {
    UnknownIsbn(Isbn),
    Overflow,
}

/// An error returned by [`Cart::subtotal_cents`].
///
/// Exactly one of [`unknown_isbn`](Self::unknown_isbn) returning `Some` and
/// [`is_overflow`](Self::is_overflow) returning `true` holds.
#[derive(Debug)]
pub struct SubtotalError {
    kind: SubtotalErrorKind,
    backtrace: Backtrace,
}

impl SubtotalError {
    fn new(kind: SubtotalErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the ISBN that is in the cart but not in the catalog, if that
    /// is what went wrong.
    #[must_use]
    pub fn unknown_isbn(&self) -> Option<&Isbn> {
        match &self.kind {
            SubtotalErrorKind::UnknownIsbn(isbn) => Some(isbn),
            SubtotalErrorKind::Overflow => None,
        }
    }

    /// Returns `true` if the subtotal was too large to fit in a `u64`.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        matches!(self.kind, SubtotalErrorKind::Overflow)
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for SubtotalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            SubtotalErrorKind::UnknownIsbn(isbn) => {
                write!(f, "ISBN {isbn} is in the cart but not in the catalog")
            }
            SubtotalErrorKind::Overflow => f.write_str("cart subtotal is too large to represent"),
        }
    }
}

impl std::error::Error for SubtotalError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9780000000002";

    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "X", 1_000).unwrap();
        catalog.add(isbn(B), "B", "Y", 250).unwrap();
        catalog.add(isbn(C), "C", "Z", 0).unwrap();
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
        assert_eq!(cart.lines().count(), 0);
        assert_eq!(cart.subtotal_cents(&Catalog::new()).unwrap(), 0);
    }

    #[test]
    fn adding_same_isbn_increases_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn("978-0-306-40615-7"), 3).unwrap();
        assert_eq!(lines(&cart), [(A.to_owned(), 5)]);
        assert_eq!(cart.item_count(), 5);
    }

    #[test]
    fn lines_are_in_first_added_order() {
        let mut cart = Cart::new();
        cart.add(isbn(B), 1).unwrap();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(C), 3).unwrap();
        cart.add(isbn(B), 4).unwrap();
        assert_eq!(
            lines(&cart),
            [(B.to_owned(), 5), (A.to_owned(), 2), (C.to_owned(), 3)]
        );
        assert_eq!(cart.item_count(), 10);
    }

    #[test]
    fn adding_zero_is_a_no_op() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 0).unwrap();
        assert!(cart.is_empty());
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(A), 0).unwrap();
        assert_eq!(lines(&cart), [(A.to_owned(), 1)]);
    }

    #[test]
    fn remove_drops_whole_line() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 3).unwrap();
        cart.add(isbn(C), 4).unwrap();

        assert_eq!(cart.remove(&isbn(B)), Some(3));
        assert_eq!(lines(&cart), [(A.to_owned(), 2), (C.to_owned(), 4)]);
        assert_eq!(cart.item_count(), 6);

        assert_eq!(cart.remove(&isbn(B)), None);
        assert_eq!(cart.item_count(), 6);
    }

    #[test]
    fn re_adding_after_remove_goes_to_end() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 1).unwrap();
        cart.remove(&isbn(A));
        cart.add(isbn(A), 1).unwrap();
        assert_eq!(lines(&cart), [(B.to_owned(), 1), (A.to_owned(), 1)]);
    }

    #[test]
    fn remove_from_empty_cart() {
        let mut cart = Cart::new();
        assert_eq!(cart.remove(&isbn(A)), None);
    }

    #[test]
    fn subtotal_sums_price_times_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 3).unwrap();
        cart.add(isbn(C), 7).unwrap();
        assert_eq!(
            cart.subtotal_cents(&catalog()).unwrap(),
            2 * 1_000 + 3 * 250
        );
    }

    #[test]
    fn subtotal_reports_unknown_isbn() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "X", 1_000).unwrap();

        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(B), 1).unwrap();
        cart.add(isbn(C), 1).unwrap();

        let err = cart.subtotal_cents(&catalog).unwrap_err();
        assert_eq!(err.unknown_isbn(), Some(&isbn(B)));
        assert!(!err.is_overflow());
        assert!(err.to_string().contains(B));
    }

    #[test]
    fn subtotal_reports_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "X", u64::MAX / 2 + 1).unwrap();
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();

        let err = cart.subtotal_cents(&catalog).unwrap_err();
        assert!(err.is_overflow());
        assert_eq!(err.unknown_isbn(), None);
    }

    #[test]
    fn subtotal_overflow_across_lines() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "X", u64::MAX).unwrap();
        catalog.add(isbn(B), "B", "Y", 1).unwrap();
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog).unwrap(), u64::MAX);
        cart.add(isbn(B), 1).unwrap();
        assert!(cart.subtotal_cents(&catalog).unwrap_err().is_overflow());
    }

    #[test]
    fn unknown_isbn_reported_before_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "X", u64::MAX).unwrap();
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 1).unwrap();
        let err = cart.subtotal_cents(&catalog).unwrap_err();
        assert_eq!(err.unknown_isbn(), Some(&isbn(B)));
    }

    #[test]
    fn add_rejects_total_overflow_and_leaves_cart_unchanged() {
        let mut cart = Cart::new();
        cart.add(isbn(A), u32::MAX - 1).unwrap();
        cart.add(isbn(B), 1).unwrap();
        assert_eq!(cart.item_count(), u32::MAX);

        let err = cart.add(isbn(C), 1).unwrap_err();
        assert_eq!(err.isbn(), &isbn(C));
        assert_eq!(err.quantity(), 1);
        assert!(cart.add(isbn(A), 1).is_err());

        assert_eq!(cart.item_count(), u32::MAX);
        assert_eq!(
            lines(&cart),
            [(A.to_owned(), u32::MAX - 1), (B.to_owned(), 1)]
        );

        // Removing frees capacity again.
        cart.remove(&isbn(B));
        cart.add(isbn(C), 1).unwrap();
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
