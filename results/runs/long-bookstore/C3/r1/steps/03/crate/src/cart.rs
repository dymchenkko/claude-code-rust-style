//! The shopping cart.

use std::backtrace::Backtrace;
use std::fmt::{self, Display, Formatter};

use crate::error::write_backtrace;
use crate::{Catalog, Isbn};

/// A shopping cart holding a quantity of copies per ISBN.
///
/// Lines are kept in the order their ISBN was first added. The cart does not
/// consult a [`Catalog`] when books are added; ISBNs unknown to the catalog
/// are reported by [`subtotal_cents`](Self::subtotal_cents).
///
/// The total number of copies across all lines never exceeds [`u32::MAX`],
/// so [`item_count`](Self::item_count) cannot overflow.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signal Processing", "A. Author", 1_500)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn, 2)?;
/// cart.add(isbn, 1)?;
///
/// assert_eq!(cart.item_count(), 3);
/// assert_eq!(cart.subtotal_cents(&catalog)?, 4_500);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cart {
    /// One entry per ISBN, in first-added order; quantities are never zero.
    lines: Vec<(Isbn, u32)>,
    /// Sum of all quantities in `lines`.
    item_count: u32,
}

impl Cart {
    /// Creates an empty cart.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn` to the cart.
    ///
    /// If `isbn` is already in the cart its quantity is increased and it
    /// keeps its original position; otherwise a new line is appended.
    /// Adding a quantity of zero does nothing.
    ///
    /// # Errors
    ///
    /// Returns a [`QuantityError`] if the cart's total number of copies would
    /// exceed [`u32::MAX`]. The cart is left unchanged in that case.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), QuantityError> {
        if quantity == 0 {
            return Ok(());
        }
        let Some(item_count) = self.item_count.checked_add(quantity) else {
            return Err(QuantityError::new(isbn, quantity));
        };

        // Each line's quantity is bounded by `item_count`, so it cannot overflow either.
        match self.lines.iter_mut().find(|(i, _)| *i == isbn) {
            Some((_, q)) => *q += quantity,
            None => self.lines.push((isbn, quantity)),
        }
        self.item_count = item_count;
        Ok(())
    }

    /// Removes `isbn` from the cart entirely, returning the quantity it had.
    ///
    /// Returns `None` if `isbn` was not in the cart. The remaining lines keep
    /// their order.
    pub fn remove(&mut self, isbn: &Isbn) -> Option<u32> {
        let index = self.lines.iter().position(|(i, _)| i == isbn)?;
        let (_, quantity) = self.lines.remove(index);
        self.item_count -= quantity;
        Some(quantity)
    }

    /// Returns the number of copies of `isbn` in the cart, or 0 if absent.
    #[must_use]
    pub fn quantity(&self, isbn: &Isbn) -> u32 {
        self.lines
            .iter()
            .find_map(|(i, q)| (i == isbn).then_some(*q))
            .unwrap_or(0)
    }

    /// Returns the total number of copies in the cart.
    #[must_use]
    pub fn item_count(&self) -> u32 {
        self.item_count
    }

    /// Returns `true` if the cart holds no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns each ISBN with its quantity, in the order ISBNs were first added.
    ///
    /// Every yielded quantity is at least 1.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Cart, Isbn};
    ///
    /// let a = Isbn::parse("9780306406157")?;
    /// let b = Isbn::parse("9780262033848")?;
    /// let mut cart = Cart::new();
    /// cart.add(a, 1)?;
    /// cart.add(b, 2)?;
    /// cart.add(a, 3)?;
    ///
    /// let lines: Vec<_> = cart.lines().collect();
    /// assert_eq!(lines, [(&a, 4), (&b, 2)]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn lines(&self) -> impl ExactSizeIterator<Item = (&Isbn, u32)> + '_ {
        self.lines.iter().map(|(isbn, q)| (isbn, *q))
    }

    /// Returns the sum of price times quantity over all lines, priced from `catalog`.
    ///
    /// An empty cart has a subtotal of 0.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if
    ///
    /// - an ISBN in the cart is not in `catalog`
    ///   ([`SubtotalError::is_missing`]); [`SubtotalError::missing_isbn`]
    ///   names the first such ISBN in line order, or
    /// - the subtotal does not fit in a `u64` ([`SubtotalError::is_overflow`]).
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let mut total: u64 = 0;
        let mut overflowed = false;
        for (isbn, quantity) in &self.lines {
            let Some(book) = catalog.get(isbn) else {
                return Err(SubtotalError::new(SubtotalErrorKind::Missing(*isbn)));
            };
            // Keep scanning after an overflow so a missing ISBN is still reported.
            match book
                .price_cents()
                .checked_mul(u64::from(*quantity))
                .and_then(|line| total.checked_add(line))
            {
                Some(t) => total = t,
                None => overflowed = true,
            }
        }
        if overflowed {
            return Err(SubtotalError::new(SubtotalErrorKind::Overflow));
        }
        Ok(total)
    }
}

/// An error returned when adding to a [`Cart`] would exceed its capacity.
///
/// A cart holds at most [`u32::MAX`] copies in total.
#[derive(Debug)]
pub struct QuantityError {
    isbn: Isbn,
    requested: u32,
    backtrace: Backtrace,
}

impl QuantityError {
    fn new(isbn: Isbn, requested: u32) -> Self {
        Self {
            isbn,
            requested,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the ISBN that could not be added.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the quantity that was requested.
    #[must_use]
    pub fn requested(&self) -> u32 {
        self.requested
    }
}

impl Display for QuantityError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "adding {} copies of ISBN {} would exceed the cart's capacity of {} copies",
            self.requested,
            self.isbn,
            u32::MAX
        )?;
        write_backtrace(f, &self.backtrace)
    }
}

impl std::error::Error for QuantityError {}

/// Why a subtotal could not be computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubtotalErrorKind {
    Missing(Isbn),
    Overflow,
}

/// An error returned when a [`Cart`] subtotal cannot be computed.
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

    /// Returns `true` if the cart holds an ISBN that is not in the catalog.
    #[must_use]
    pub fn is_missing(&self) -> bool {
        matches!(self.kind, SubtotalErrorKind::Missing(_))
    }

    /// Returns the ISBN that is not in the catalog, if that is the cause.
    #[must_use]
    pub fn missing_isbn(&self) -> Option<&Isbn> {
        match &self.kind {
            SubtotalErrorKind::Missing(isbn) => Some(isbn),
            SubtotalErrorKind::Overflow => None,
        }
    }

    /// Returns `true` if the subtotal is too large to represent.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        matches!(self.kind, SubtotalErrorKind::Overflow)
    }
}

impl Display for SubtotalError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.kind {
            SubtotalErrorKind::Missing(isbn) => {
                write!(f, "ISBN {isbn} in the cart is not in the catalog")?;
            }
            SubtotalErrorKind::Overflow => {
                f.write_str("cart subtotal is too large to represent")?;
            }
        }
        write_backtrace(f, &self.backtrace)
    }
}

impl std::error::Error for SubtotalError {}
