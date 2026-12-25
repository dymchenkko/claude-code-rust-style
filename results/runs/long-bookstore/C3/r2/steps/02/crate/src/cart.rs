//! The shopping cart.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;

use crate::{Catalog, Isbn};

/// One ISBN in a [`Cart`] together with the number of copies wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

    /// Returns the number of copies on this line; always at least 1.
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// A shopping cart holding quantities of books, identified by [`Isbn`].
///
/// A cart only records ISBNs and quantities; prices are looked up in a
/// [`Catalog`] when computing the [subtotal](Self::subtotal_cents). Each ISBN
/// appears on at most one line, and lines keep the order in which their
/// ISBN was first added. The total number of copies never exceeds
/// [`u32::MAX`].
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Isbn};
///
/// let signals = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(signals, "Signals", "A. Writer", 2_499)?;
///
/// let mut cart = Cart::new();
/// cart.add(signals, 1);
/// cart.add(signals, 2);
/// assert_eq!(cart.item_count(), 3);
/// assert_eq!(cart.subtotal_cents(&catalog)?, 3 * 2_499);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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

    /// Adds `quantity` copies of `isbn` to the cart.
    ///
    /// If `isbn` is already in the cart its quantity increases and its line
    /// keeps its position; otherwise a new line is appended. Adding zero
    /// copies does nothing.
    ///
    /// # Panics
    ///
    /// Panics if the cart's total number of copies would exceed [`u32::MAX`].
    pub fn add(&mut self, isbn: Isbn, quantity: u32) {
        if quantity == 0 {
            return;
        }
        let Some(total) = self.item_count.checked_add(quantity) else {
            panic!(
                "cart overflow: adding {quantity} copies of {isbn} to {} exceeds u32::MAX",
                self.item_count
            );
        };
        self.item_count = total;
        // The per-line quantity is bounded by the total, so it cannot overflow.
        match self.lines.iter_mut().find(|l| l.isbn == isbn) {
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
    }

    /// Removes `isbn` and all its copies from the cart.
    ///
    /// Returns `true` if `isbn` was in the cart. Adding it again later
    /// appends a new line at the end.
    pub fn remove(&mut self, isbn: &Isbn) -> bool {
        let Some(pos) = self.lines.iter().position(|l| l.isbn == *isbn) else {
            return false;
        };
        let line = self.lines.remove(pos);
        self.item_count -= line.quantity;
        true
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
        self.item_count
    }

    /// Returns `true` if the cart holds no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns the cart's lines in the order their ISBNs were first added.
    #[must_use]
    pub fn lines(&self) -> &[CartLine] {
        &self.lines
    }

    /// Returns the sum of price times quantity over all lines, in cents.
    ///
    /// Prices are taken from `catalog`. An empty cart has a subtotal of 0.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if
    ///
    /// - one or more ISBNs in the cart are not in `catalog`
    ///   ([`SubtotalError::missing`] lists all of them, in line order), or
    /// - the subtotal does not fit in a `u64` ([`SubtotalError::is_overflow`]).
    ///
    /// Missing ISBNs are reported in preference to overflow.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let mut missing = Vec::new();
        let mut total: Option<u64> = Some(0);
        for line in &self.lines {
            match catalog.get(&line.isbn) {
                Some(book) => {
                    let line_total = book.price_cents().checked_mul(line.quantity.into());
                    total = total.zip(line_total).and_then(|(t, p)| t.checked_add(p));
                }
                None => missing.push(line.isbn),
            }
        }
        if !missing.is_empty() {
            return Err(SubtotalError::new(ErrorKind::Missing(missing)));
        }
        total.ok_or_else(|| SubtotalError::new(ErrorKind::Overflow))
    }
}

#[derive(Debug)]
enum ErrorKind {
    Missing(Vec<Isbn>),
    Overflow,
}

/// Error returned when a [`Cart`] subtotal cannot be computed.
#[derive(Debug)]
pub struct SubtotalError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl SubtotalError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if some ISBNs in the cart are not in the catalog.
    #[must_use]
    pub fn is_missing(&self) -> bool {
        matches!(self.kind, ErrorKind::Missing(_))
    }

    /// Returns `true` if the subtotal does not fit in a `u64`.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        matches!(self.kind, ErrorKind::Overflow)
    }

    /// Returns the ISBNs missing from the catalog, in cart line order.
    ///
    /// The slice is empty unless [`is_missing`](Self::is_missing) is `true`.
    #[must_use]
    pub fn missing(&self) -> &[Isbn] {
        match &self.kind {
            ErrorKind::Missing(isbns) => isbns,
            ErrorKind::Overflow => &[],
        }
    }
}

impl fmt::Display for SubtotalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::Missing(isbns) => {
                f.write_str("cart contains ISBNs not in the catalog:")?;
                for isbn in isbns {
                    write!(f, " {isbn}")?;
                }
            }
            ErrorKind::Overflow => f.write_str("cart subtotal exceeds u64::MAX cents")?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for SubtotalError {}
