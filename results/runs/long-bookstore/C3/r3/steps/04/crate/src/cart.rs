//! A shopping cart holding quantities of books, identified by ISBN.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;

use crate::{Catalog, Isbn};

/// One entry in a [`Cart`] or [`Order`](crate::Order): an ISBN and a number of copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Line {
    isbn: Isbn,
    quantity: u32,
}

impl Line {
    /// Returns the ISBN of the book on this line.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the number of copies on this line; always at least 1.
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// A shopping cart: a list of ISBNs with quantities, in the order first added.
///
/// The cart does not hold prices or check ISBNs against a catalog; that happens
/// when the cart is priced with [`subtotal_cents`](Self::subtotal_cents). The
/// total number of copies in a cart never exceeds [`u32::MAX`].
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Isbn};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let a = Isbn::parse("9780306406157")?;
/// let b = Isbn::parse("9780131103627")?;
///
/// let mut cart = Cart::new();
/// cart.add(a, 1)?;
/// cart.add(b, 3)?;
/// cart.add(a, 1)?;
/// assert_eq!(cart.item_count(), 5);
///
/// let lines: Vec<_> = cart.lines().map(|l| (*l.isbn(), l.quantity())).collect();
/// assert_eq!(lines, [(a, 2), (b, 3)]);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cart {
    // A Vec keeps first-added order; carts are small, so linear lookup is fine.
    lines: Vec<Line>,
}

impl Cart {
    /// Creates an empty cart.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies of `isbn` to the cart.
    ///
    /// If `isbn` is already in the cart its quantity is increased and its
    /// position is kept; otherwise a new line is appended. Adding a quantity of
    /// 0 leaves the cart unchanged and does not create a line.
    ///
    /// # Errors
    ///
    /// Returns a [`QuantityError`] if the cart's total number of copies would
    /// exceed [`u32::MAX`]. The cart is left unchanged in that case.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), QuantityError> {
        if quantity == 0 {
            return Ok(());
        }
        if self.item_count().checked_add(quantity).is_none() {
            return Err(QuantityError::new(isbn, quantity));
        }
        // Cannot overflow: a line's quantity is at most the cart total, which
        // was just checked.
        match self.lines.iter_mut().find(|l| l.isbn == isbn) {
            Some(line) => line.quantity += quantity,
            None => self.lines.push(Line { isbn, quantity }),
        }
        Ok(())
    }

    /// Removes `isbn` from the cart entirely, returning the quantity it had.
    ///
    /// Returns `None`, leaving the cart unchanged, if `isbn` was not in the cart.
    /// The remaining lines keep their order.
    pub fn remove(&mut self, isbn: &Isbn) -> Option<u32> {
        let index = self.lines.iter().position(|l| l.isbn == *isbn)?;
        Some(self.lines.remove(index).quantity)
    }

    /// Returns the number of copies of `isbn` in the cart, or 0 if absent.
    #[must_use]
    pub fn quantity(&self, isbn: &Isbn) -> u32 {
        self.lines
            .iter()
            .find(|l| l.isbn == *isbn)
            .map_or(0, |l| l.quantity)
    }

    /// Returns the total number of copies across all lines.
    #[must_use]
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: `add` keeps the total within `u32`.
        self.lines.iter().map(|l| l.quantity).sum()
    }

    /// Returns `true` if the cart has no lines.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns the cart's lines in the order their ISBNs were first added.
    #[must_use]
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &Line> + DoubleEndedIterator {
        self.lines.iter()
    }

    /// Returns the sum of price times quantity over all lines, in cents.
    ///
    /// Prices are looked up in `catalog` at the time of the call.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if
    ///
    /// - an ISBN in the cart is not in `catalog`
    ///   ([`SubtotalError::is_unknown_isbn`]); the first such ISBN, in line
    ///   order, is available via [`SubtotalError::isbn`], or
    /// - the subtotal does not fit in a `u64` ([`SubtotalError::is_overflow`]).
    ///
    /// An empty cart has a subtotal of 0.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        // `None` once the running total has overflowed. Keep scanning so an
        // unknown ISBN is still reported in preference to an overflow.
        let mut total = Some(0_u64);
        for line in &self.lines {
            let book = catalog
                .get(&line.isbn)
                .ok_or_else(|| SubtotalError::new(SubtotalErrorKind::UnknownIsbn(line.isbn)))?;
            total = total.and_then(|t| {
                book.price_cents()
                    .checked_mul(u64::from(line.quantity))?
                    .checked_add(t)
            });
        }
        total.ok_or_else(|| SubtotalError::new(SubtotalErrorKind::Overflow))
    }
}

/// The error returned when adding to a [`Cart`] would make it too large.
///
/// A cart holds at most [`u32::MAX`] copies in total.
#[derive(Debug)]
pub struct QuantityError {
    isbn: Isbn,
    quantity: u32,
    backtrace: Backtrace,
}

impl QuantityError {
    fn new(isbn: Isbn, quantity: u32) -> Self {
        Self {
            isbn,
            quantity,
            backtrace: Backtrace::capture(),
        }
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
}

impl fmt::Display for QuantityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot add {} copies of {}: cart would exceed {} copies",
            self.quantity,
            self.isbn,
            u32::MAX
        )?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for QuantityError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubtotalErrorKind {
    UnknownIsbn(Isbn),
    Overflow,
}

/// The error returned when a [`Cart`]'s subtotal cannot be computed.
///
/// Use the `is_*` methods to find out what went wrong.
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
    pub fn is_unknown_isbn(&self) -> bool {
        matches!(self.kind, SubtotalErrorKind::UnknownIsbn(_))
    }

    /// Returns `true` if the subtotal is too large to fit in a `u64`.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        matches!(self.kind, SubtotalErrorKind::Overflow)
    }

    /// Returns the ISBN missing from the catalog.
    ///
    /// Returns `None` unless [`is_unknown_isbn`](Self::is_unknown_isbn) is `true`.
    #[must_use]
    pub fn isbn(&self) -> Option<&Isbn> {
        match &self.kind {
            SubtotalErrorKind::UnknownIsbn(isbn) => Some(isbn),
            SubtotalErrorKind::Overflow => None,
        }
    }
}

impl fmt::Display for SubtotalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            SubtotalErrorKind::UnknownIsbn(isbn) => {
                write!(f, "cart contains ISBN {isbn}, which is not in the catalog")?;
            }
            SubtotalErrorKind::Overflow => f.write_str("cart subtotal overflows u64 cents")?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for SubtotalError {}
