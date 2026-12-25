//! The shopping cart.

use std::backtrace::Backtrace;
use std::fmt;

use crate::{Catalog, Isbn};

/// One line of a [`Cart`]: an ISBN and how many copies of it are in the cart.
///
/// Lines are read through [`Cart::lines`]. A line's quantity is never zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CartLine {
    isbn: Isbn,
    quantity: u32,
}

impl CartLine {
    /// Returns the ISBN on this line.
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

/// A shopping cart holding copies of books, identified by [`Isbn`].
///
/// The cart only records ISBNs and quantities; prices are looked up in a
/// [`Catalog`] when computing the [subtotal](Cart::subtotal_cents).
///
/// The total number of copies in a cart never exceeds [`u32::MAX`].
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Isbn};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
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
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cart {
    /// Lines in the order their ISBNs were first added. No two lines share
    /// an ISBN, no quantity is zero, and the quantities sum to at most
    /// `u32::MAX`.
    lines: Vec<CartLine>,
}

impl Cart {
    /// Creates an empty cart.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of the book with the given ISBN.
    ///
    /// If the ISBN is already in the cart its quantity is increased and the
    /// line keeps its position; otherwise a new line is appended. Adding zero
    /// copies does nothing.
    ///
    /// The ISBN does not need to be in any catalog; that is checked by
    /// [`subtotal_cents`](Self::subtotal_cents).
    ///
    /// # Errors
    ///
    /// Returns an [`AddToCartError`] if the total number of copies in the cart
    /// would exceed [`u32::MAX`]. The cart is left unchanged.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Cart, Isbn};
    ///
    /// let isbn = Isbn::parse("9780306406157").unwrap();
    /// let mut cart = Cart::new();
    /// cart.add(isbn.clone(), u32::MAX).unwrap();
    /// assert!(cart.add(isbn, 1).unwrap_err().is_too_many_items());
    /// ```
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), AddToCartError> {
        if quantity == 0 {
            return Ok(());
        }
        if self.item_count().checked_add(quantity).is_none() {
            return Err(AddToCartError::too_many_items(isbn, quantity));
        }
        match self.lines.iter_mut().find(|line| line.isbn == isbn) {
            // Cannot overflow: this line's quantity is part of the checked total.
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
        Ok(())
    }

    /// Removes the given ISBN from the cart entirely, whatever its quantity.
    ///
    /// Returns the quantity that was removed, or `None` if the ISBN was not in
    /// the cart. If the ISBN is added again later, it goes to the end of
    /// [`lines`](Self::lines).
    pub fn remove(&mut self, isbn: &Isbn) -> Option<u32> {
        let index = self.lines.iter().position(|line| &line.isbn == isbn)?;
        Some(self.lines.remove(index).quantity)
    }

    /// Returns the total number of copies in the cart, across all ISBNs.
    #[must_use]
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: `add` keeps the total within `u32::MAX`.
        self.lines.iter().map(|line| line.quantity).sum()
    }

    /// Returns the number of copies of the given ISBN in the cart, or 0 if it
    /// is not in the cart.
    #[must_use]
    pub fn quantity(&self, isbn: &Isbn) -> u32 {
        self.lines
            .iter()
            .find(|line| &line.isbn == isbn)
            .map_or(0, |line| line.quantity)
    }

    /// Returns `true` if the cart holds no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns the cart's lines, one per ISBN, in the order the ISBNs were
    /// first added.
    pub fn lines(&self) -> impl Iterator<Item = &CartLine> {
        self.lines.iter()
    }

    /// Returns the sum of each book's catalog price times its quantity, in
    /// cents.
    ///
    /// An empty cart has a subtotal of 0.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if:
    ///
    /// - any ISBN in the cart is not in `catalog`
    ///   ([`SubtotalError::missing_isbns`] lists all of them, in line order), or
    /// - the subtotal does not fit in a `u64`
    ///   ([`SubtotalError::is_overflow`]).
    ///
    /// Missing ISBNs are reported in preference to overflow.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Cart, Catalog, Isbn};
    ///
    /// let isbn = Isbn::parse("9780306406157").unwrap();
    /// let mut cart = Cart::new();
    /// cart.add(isbn.clone(), 1).unwrap();
    ///
    /// let err = cart.subtotal_cents(&Catalog::new()).unwrap_err();
    /// assert_eq!(err.missing_isbns(), [isbn]);
    /// ```
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let mut missing = Vec::new();
        let mut total: Option<u64> = Some(0);
        for line in &self.lines {
            match catalog.get(&line.isbn) {
                Some(book) => {
                    total = total.and_then(|t| {
                        book.price_cents()
                            .checked_mul(u64::from(line.quantity))?
                            .checked_add(t)
                    });
                }
                None => missing.push(line.isbn.clone()),
            }
        }
        if !missing.is_empty() {
            return Err(SubtotalError::new(SubtotalErrorKind::MissingBooks(missing)));
        }
        total.ok_or_else(|| SubtotalError::new(SubtotalErrorKind::Overflow))
    }
}

/// The error returned when books cannot be added to a [`Cart`].
#[derive(Debug)]
pub struct AddToCartError {
    isbn: Isbn,
    quantity: u32,
    backtrace: Backtrace,
}

impl AddToCartError {
    fn too_many_items(isbn: Isbn, quantity: u32) -> Self {
        Self {
            isbn,
            quantity,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if adding the books would have made the total number
    /// of copies in the cart exceed [`u32::MAX`].
    ///
    /// This is currently the only reason [`Cart::add`] can fail.
    #[must_use]
    pub fn is_too_many_items(&self) -> bool {
        true
    }

    /// Returns the ISBN that could not be added.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the quantity that could not be added.
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for AddToCartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot add {} copies of ISBN {}: the cart would hold more than {} items",
            self.quantity,
            self.isbn,
            u32::MAX
        )
    }
}

impl std::error::Error for AddToCartError {}

/// The error returned when a [`Cart`]'s subtotal cannot be computed.
///
/// Use [`is_missing_books`](Self::is_missing_books) /
/// [`missing_isbns`](Self::missing_isbns) and
/// [`is_overflow`](Self::is_overflow) to find out what went wrong.
#[derive(Debug)]
pub struct SubtotalError {
    kind: SubtotalErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum SubtotalErrorKind {
    /// Never empty.
    MissingBooks(Vec<Isbn>),
    Overflow,
}

impl SubtotalError {
    fn new(kind: SubtotalErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if one or more ISBNs in the cart are not in the
    /// catalog. See [`missing_isbns`](Self::missing_isbns) for which.
    #[must_use]
    pub fn is_missing_books(&self) -> bool {
        matches!(self.kind, SubtotalErrorKind::MissingBooks(_))
    }

    /// Returns the ISBNs in the cart that are not in the catalog, in the
    /// order they appear in the cart.
    ///
    /// Empty unless [`is_missing_books`](Self::is_missing_books) is `true`.
    #[must_use]
    pub fn missing_isbns(&self) -> &[Isbn] {
        match &self.kind {
            SubtotalErrorKind::MissingBooks(isbns) => isbns,
            SubtotalErrorKind::Overflow => &[],
        }
    }

    /// Returns `true` if the subtotal is too large to fit in a `u64`.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        matches!(self.kind, SubtotalErrorKind::Overflow)
    }

    /// Returns the backtrace captured when this error was created.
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
            SubtotalErrorKind::MissingBooks(isbns) => {
                f.write_str("cart contains ISBNs not in the catalog: ")?;
                for (i, isbn) in isbns.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{isbn}")?;
                }
                Ok(())
            }
            SubtotalErrorKind::Overflow => f.write_str("cart subtotal is too large to represent"),
        }
    }
}

impl std::error::Error for SubtotalError {}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9781861972712";
    const D: &str = "9790000000001";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Signals", "Ada", 1_500).unwrap();
        catalog.add(isbn(B), "Systems", "Grace", 2_500).unwrap();
        catalog.add(isbn(C), "Structures", "Ada", 999).unwrap();
        catalog
    }

    fn line_pairs(cart: &Cart) -> Vec<(String, u32)> {
        cart.lines()
            .map(|line| (line.isbn().to_string(), line.quantity()))
            .collect()
    }

    #[test]
    fn new_cart_is_empty() {
        let cart = Cart::new();
        assert!(cart.is_empty());
        assert_eq!(cart.item_count(), 0);
        assert_eq!(cart.lines().count(), 0);
        assert_eq!(cart.quantity(&isbn(A)), 0);
        assert_eq!(cart.subtotal_cents(&catalog()).unwrap(), 0);
        assert_eq!(cart.subtotal_cents(&Catalog::new()).unwrap(), 0);
    }

    #[test]
    fn add_accumulates_quantity_for_same_isbn() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn("978-0-306-40615-7"), 3).unwrap();
        assert_eq!(cart.quantity(&isbn(A)), 5);
        assert_eq!(cart.item_count(), 5);
        assert_eq!(cart.lines().count(), 1);
    }

    #[test]
    fn lines_keep_first_added_order() {
        let mut cart = Cart::new();
        cart.add(isbn(C), 1).unwrap();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 3).unwrap();
        cart.add(isbn(C), 4).unwrap();
        assert_eq!(
            line_pairs(&cart),
            [(C.to_owned(), 5), (A.to_owned(), 2), (B.to_owned(), 3)]
        );
        assert_eq!(cart.item_count(), 10);
    }

    #[test]
    fn adding_zero_is_a_no_op() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 0).unwrap();
        assert!(cart.is_empty());
        cart.add(isbn(B), 1).unwrap();
        cart.add(isbn(B), 0).unwrap();
        assert_eq!(line_pairs(&cart), [(B.to_owned(), 1)]);
    }

    #[test]
    fn remove_drops_the_whole_line() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 3).unwrap();
        cart.add(isbn(C), 4).unwrap();

        assert_eq!(cart.remove(&isbn(B)), Some(3));
        assert_eq!(line_pairs(&cart), [(A.to_owned(), 2), (C.to_owned(), 4)]);
        assert_eq!(cart.item_count(), 6);
        assert_eq!(cart.quantity(&isbn(B)), 0);
    }

    #[test]
    fn remove_missing_isbn_does_nothing() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        assert_eq!(cart.remove(&isbn(B)), None);
        assert_eq!(line_pairs(&cart), [(A.to_owned(), 2)]);
    }

    #[test]
    fn re_adding_after_remove_goes_to_the_end() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 1).unwrap();
        cart.remove(&isbn(A));
        cart.add(isbn(A), 1).unwrap();
        assert_eq!(line_pairs(&cart), [(B.to_owned(), 1), (A.to_owned(), 1)]);
    }

    #[test]
    fn remove_last_line_empties_cart() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.remove(&isbn(A));
        assert!(cart.is_empty());
        assert_eq!(cart.item_count(), 0);
    }

    #[test]
    fn add_rejects_total_over_u32_max() {
        let mut cart = Cart::new();
        cart.add(isbn(A), u32::MAX - 1).unwrap();
        cart.add(isbn(B), 1).unwrap();
        assert_eq!(cart.item_count(), u32::MAX);

        let before = cart.clone();
        for target in [A, C] {
            let err = cart.add(isbn(target), 1).unwrap_err();
            assert!(err.is_too_many_items());
            assert_eq!(err.isbn(), &isbn(target));
            assert_eq!(err.quantity(), 1);
            assert!(err.to_string().contains(target), "{err}");
        }
        assert_eq!(cart, before, "failed add must leave the cart unchanged");
        // Zero is still fine at the limit.
        cart.add(isbn(C), 0).unwrap();
    }

    #[test]
    fn subtotal_sums_price_times_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap(); // 2 * 1500
        cart.add(isbn(B), 1).unwrap(); // 1 * 2500
        cart.add(isbn(C), 3).unwrap(); // 3 * 999
        assert_eq!(
            cart.subtotal_cents(&catalog()).unwrap(),
            3_000 + 2_500 + 2_997
        );
    }

    #[test]
    fn subtotal_reports_every_missing_isbn_in_line_order() {
        let mut cart = Cart::new();
        cart.add(isbn(D), 1).unwrap();
        cart.add(isbn(A), 1).unwrap();

        let mut partial = Catalog::new();
        partial.add(isbn(A), "Signals", "Ada", 1_500).unwrap();
        let other = isbn("9781234567897");
        cart.add(other.clone(), 1).unwrap();

        let err = cart.subtotal_cents(&partial).unwrap_err();
        assert!(err.is_missing_books());
        assert!(!err.is_overflow());
        assert_eq!(err.missing_isbns(), [isbn(D), other]);
        let msg = err.to_string();
        assert!(msg.contains(D) && msg.contains("9781234567897"), "{msg}");
    }

    #[test]
    fn subtotal_overflow_is_reported() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Pricey", "Ada", u64::MAX).unwrap();
        catalog.add(isbn(B), "Cheap", "Ada", 1).unwrap();

        // Multiplication overflow.
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        let err = cart.subtotal_cents(&catalog).unwrap_err();
        assert!(err.is_overflow());
        assert!(!err.is_missing_books());
        assert!(err.missing_isbns().is_empty());

        // Addition overflow.
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(B), 1).unwrap();
        assert!(cart.subtotal_cents(&catalog).unwrap_err().is_overflow());

        // Exactly u64::MAX is fine.
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog).unwrap(), u64::MAX);
    }

    #[test]
    fn missing_books_take_precedence_over_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Pricey", "Ada", u64::MAX).unwrap();
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(D), 1).unwrap();
        let err = cart.subtotal_cents(&catalog).unwrap_err();
        assert!(err.is_missing_books());
        assert_eq!(err.missing_isbns(), [isbn(D)]);
    }

    #[test]
    fn errors_are_send_sync_and_std_error() {
        fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
        assert_traits::<AddToCartError>();
        assert_traits::<SubtotalError>();
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_traits<T: Send + Sync>() {}
        assert_traits::<Cart>();
        assert_traits::<CartLine>();
    }
}
