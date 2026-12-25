//! The shopping cart.

use std::backtrace::Backtrace;
use std::fmt;

use crate::{Catalog, Isbn};

/// One line of a [`Cart`]: an ISBN and how many copies of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CartLine {
    isbn: Isbn,
    quantity: u32,
}

impl CartLine {
    /// Returns the ISBN on this line.
    #[must_use]
    pub const fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies on this line. Always at least 1.
    #[must_use]
    pub const fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// The books a customer intends to buy.
///
/// A cart holds ISBNs and quantities only; prices come from a [`Catalog`]
/// when [`subtotal_cents`](Self::subtotal_cents) is called. Lines are kept in
/// the order their ISBNs were first added.
///
/// The total number of copies never exceeds [`u32::MAX`], so
/// [`item_count`](Self::item_count) cannot overflow.
///
/// # Example
///
/// ```
/// use bookshop::{Cart, Catalog, Isbn};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "A. Author", 2_499)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2)?;
/// assert_eq!(cart.item_count(), 2);
/// assert_eq!(cart.subtotal_cents(&catalog)?, 4_998);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cart {
    lines: Vec<CartLine>,
    item_count: u32,
}

impl Cart {
    /// Creates an empty cart.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            lines: Vec::new(),
            item_count: 0,
        }
    }

    /// Adds `quantity` copies of a book to the cart.
    ///
    /// If the ISBN is already in the cart its quantity increases and the line
    /// keeps its position; otherwise a new line is appended. Adding a quantity
    /// of 0 does nothing. The ISBN is not checked against any catalog.
    ///
    /// # Errors
    ///
    /// Returns a [`QuantityOverflowError`] if the cart's total number of
    /// copies would exceed [`u32::MAX`]. The cart is left unchanged.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), QuantityOverflowError> {
        if quantity == 0 {
            return Ok(());
        }
        let Some(item_count) = self.item_count.checked_add(quantity) else {
            return Err(QuantityOverflowError::new(isbn, quantity));
        };
        // Each line's quantity is at most the total, so it cannot overflow.
        if let Some(line) = self.lines.iter_mut().find(|line| line.isbn == isbn) {
            line.quantity += quantity;
        } else {
            self.lines.push(CartLine { isbn, quantity });
        }
        self.item_count = item_count;
        Ok(())
    }

    /// Removes an ISBN from the cart entirely.
    ///
    /// Returns the quantity that was removed, or `None` if the ISBN was not in
    /// the cart. The order of the remaining lines is preserved.
    pub fn remove(&mut self, isbn: &Isbn) -> Option<u32> {
        let index = self.lines.iter().position(|line| &line.isbn == isbn)?;
        let line = self.lines.remove(index);
        self.item_count -= line.quantity;
        Some(line.quantity)
    }

    /// Returns the total number of copies in the cart, across all lines.
    #[must_use]
    pub const fn item_count(&self) -> u32 {
        self.item_count
    }

    /// Returns `true` if the cart has no lines.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns the cart's lines, in the order their ISBNs were first added.
    #[must_use]
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &CartLine> + '_ {
        self.lines.iter()
    }

    /// Returns the cart's total price in cents: the sum of price times quantity.
    ///
    /// Prices are looked up in `catalog`. An empty cart costs 0.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`]:
    ///
    /// - [`SubtotalError::is_missing_isbn`] if any ISBN in the cart is not in
    ///   the catalog. [`SubtotalError::missing_isbns`] lists all of them, in
    ///   cart order. This is checked first.
    /// - [`SubtotalError::is_overflow`] if the total does not fit in a `u64`.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let missing: Vec<Isbn> = self
            .lines
            .iter()
            .filter(|line| !catalog.contains(&line.isbn))
            .map(|line| line.isbn.clone())
            .collect();
        if !missing.is_empty() {
            return Err(SubtotalError::new(ErrorKind::Missing(missing)));
        }

        self.lines
            .iter()
            .filter_map(|line| {
                catalog
                    .get(&line.isbn)
                    .map(|book| (book.price_cents(), line.quantity))
            })
            .try_fold(0_u64, |total, (price, quantity)| {
                price
                    .checked_mul(u64::from(quantity))
                    .and_then(|cost| total.checked_add(cost))
            })
            .ok_or_else(|| SubtotalError::new(ErrorKind::Overflow))
    }
}

/// Copies could not be added because the cart's total would exceed [`u32::MAX`].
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

    /// Returns the ISBN that could not be added.
    #[must_use]
    pub const fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the quantity that could not be added.
    #[must_use]
    pub const fn quantity(&self) -> u32 {
        self.quantity
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub const fn backtrace(&self) -> &Backtrace {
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

/// The cart's subtotal could not be computed.
///
/// Use [`is_missing_isbn`](Self::is_missing_isbn) and
/// [`is_overflow`](Self::is_overflow) to find out what went wrong. Exactly
/// one of them returns `true`.
#[derive(Debug)]
pub struct SubtotalError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ErrorKind {
    /// Non-empty, in cart order.
    Missing(Vec<Isbn>),
    Overflow,
}

impl SubtotalError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the cart holds ISBNs that are not in the catalog.
    #[must_use]
    pub const fn is_missing_isbn(&self) -> bool {
        matches!(self.kind, ErrorKind::Missing(_))
    }

    /// Returns `true` if the subtotal does not fit in a `u64`.
    #[must_use]
    pub const fn is_overflow(&self) -> bool {
        matches!(self.kind, ErrorKind::Overflow)
    }

    /// Returns the ISBNs not found in the catalog, in cart order.
    ///
    /// Non-empty if [`is_missing_isbn`](Self::is_missing_isbn) is `true`, and
    /// empty otherwise.
    #[must_use]
    pub fn missing_isbns(&self) -> &[Isbn] {
        match &self.kind {
            ErrorKind::Missing(isbns) => isbns,
            ErrorKind::Overflow => &[],
        }
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub const fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for SubtotalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::Missing(isbns) => {
                f.write_str("cart holds ISBNs not in the catalog: ")?;
                for (i, isbn) in isbns.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{isbn}")?;
                }
                Ok(())
            }
            ErrorKind::Overflow => f.write_str("cart subtotal does not fit in a u64"),
        }
    }
}

impl std::error::Error for SubtotalError {}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9780000000002";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn lines(cart: &Cart) -> Vec<(String, u32)> {
        cart.lines()
            .map(|line| (line.isbn().to_string(), line.quantity()))
            .collect()
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "X", 1_000).unwrap();
        catalog.add(isbn(B), "B", "Y", 250).unwrap();
        catalog
    }

    #[test]
    fn new_cart_is_empty() {
        let cart = Cart::new();
        assert!(cart.is_empty());
        assert_eq!(cart.item_count(), 0);
        assert_eq!(cart.lines().len(), 0);
        assert_eq!(cart.subtotal_cents(&Catalog::new()).unwrap(), 0);
    }

    #[test]
    fn add_new_and_repeated_isbns() {
        let mut cart = Cart::new();
        cart.add(isbn(B), 2).unwrap();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(B), 3).unwrap();

        assert_eq!(cart.item_count(), 6);
        assert_eq!(lines(&cart), [(B.to_owned(), 5), (A.to_owned(), 1)]);
    }

    #[test]
    fn add_zero_is_a_no_op() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 0).unwrap();
        assert!(cart.is_empty());

        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(A), 0).unwrap();
        assert_eq!(lines(&cart), [(A.to_owned(), 2)]);
    }

    #[test]
    fn remove_drops_whole_line_and_keeps_order() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(B), 4).unwrap();
        cart.add(isbn(C), 2).unwrap();

        assert_eq!(cart.remove(&isbn(B)), Some(4));
        assert_eq!(cart.item_count(), 3);
        assert_eq!(lines(&cart), [(A.to_owned(), 1), (C.to_owned(), 2)]);

        assert_eq!(cart.remove(&isbn(B)), None);
        assert_eq!(cart.item_count(), 3);
    }

    #[test]
    fn re_adding_after_remove_goes_to_the_end() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(B), 1).unwrap();
        cart.remove(&isbn(A));
        cart.add(isbn(A), 7).unwrap();
        assert_eq!(lines(&cart), [(B.to_owned(), 1), (A.to_owned(), 7)]);
    }

    #[test]
    fn add_overflow_is_rejected_and_cart_unchanged() {
        let mut cart = Cart::new();
        cart.add(isbn(A), u32::MAX - 1).unwrap();
        cart.add(isbn(B), 1).unwrap();
        assert_eq!(cart.item_count(), u32::MAX);

        // Overflow of the total, even though the line itself would fit.
        let err = cart.add(isbn(B), 1).unwrap_err();
        assert_eq!(err.isbn(), &isbn(B));
        assert_eq!(err.quantity(), 1);
        assert_eq!(
            err.to_string(),
            format!(
                "cannot add 1 copies of ISBN {B}: cart would exceed {} items",
                u32::MAX
            )
        );

        assert!(cart.add(isbn(C), 1).is_err());
        assert_eq!(cart.item_count(), u32::MAX);
        assert_eq!(
            lines(&cart),
            [(A.to_owned(), u32::MAX - 1), (B.to_owned(), 1)]
        );
    }

    #[test]
    fn subtotal_sums_price_times_quantity() {
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 3).unwrap();
        assert_eq!(
            cart.subtotal_cents(&catalog()).unwrap(),
            2 * 1_000 + 3 * 250
        );
    }

    #[test]
    fn subtotal_reports_every_missing_isbn_in_cart_order() {
        let mut cart = Cart::new();
        let d = "9780000000019";
        cart.add(isbn(d), 1).unwrap();
        cart.add(isbn(A), 1).unwrap();
        cart.add(isbn(C), 1).unwrap();

        let err = cart.subtotal_cents(&catalog()).unwrap_err();
        assert!(err.is_missing_isbn());
        assert!(!err.is_overflow());
        assert_eq!(err.missing_isbns(), [isbn(d), isbn(C)]);
        assert_eq!(
            err.to_string(),
            format!("cart holds ISBNs not in the catalog: {d}, {C}")
        );
    }

    #[test]
    fn subtotal_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "X", u64::MAX).unwrap();
        catalog.add(isbn(B), "B", "Y", 1).unwrap();

        // Multiplication overflow.
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        let err = cart.subtotal_cents(&catalog).unwrap_err();
        assert!(err.is_overflow());
        assert!(!err.is_missing_isbn());
        assert!(err.missing_isbns().is_empty());
        assert_eq!(err.to_string(), "cart subtotal does not fit in a u64");

        // Addition overflow.
        let mut cart = Cart::new();
        cart.add(isbn(A), 1).unwrap();
        assert_eq!(cart.subtotal_cents(&catalog).unwrap(), u64::MAX);
        cart.add(isbn(B), 1).unwrap();
        assert!(cart.subtotal_cents(&catalog).unwrap_err().is_overflow());
    }

    #[test]
    fn missing_isbn_takes_precedence_over_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "X", u64::MAX).unwrap();
        let mut cart = Cart::new();
        cart.add(isbn(A), 2).unwrap();
        cart.add(isbn(B), 1).unwrap();
        let err = cart.subtotal_cents(&catalog).unwrap_err();
        assert_eq!(err.missing_isbns(), [isbn(B)]);
    }

    #[test]
    fn types_are_send_and_sync() {
        const fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Cart>();
        assert_send_sync::<CartLine>();
        assert_send_sync::<QuantityOverflowError>();
        assert_send_sync::<SubtotalError>();
    }
}
