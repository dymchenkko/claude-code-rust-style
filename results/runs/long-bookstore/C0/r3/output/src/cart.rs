//! The shopping cart.

use std::fmt;

use crate::{Catalog, Isbn};

/// One ISBN in a [`Cart`] together with how many copies are wanted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CartLine {
    isbn: Isbn,
    quantity: u32,
}

impl CartLine {
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Number of copies; always at least 1.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }
}

/// Returned by [`Cart::add`] when the cart's total number of copies would
/// exceed `u32::MAX`. The cart is unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuantityOverflow;

impl fmt::Display for QuantityOverflow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cart quantity would overflow")
    }
}

impl std::error::Error for QuantityOverflow {}

/// Why [`Cart::subtotal_cents`] could not compute a subtotal.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SubtotalError {
    /// The cart contains an ISBN that is not in the catalog.
    UnknownIsbn(Isbn),
    /// The subtotal does not fit in a `u64` number of cents.
    Overflow,
}

impl fmt::Display for SubtotalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SubtotalError::UnknownIsbn(isbn) => {
                write!(f, "ISBN {isbn} in cart is not in the catalog")
            }
            SubtotalError::Overflow => write!(f, "cart subtotal overflows"),
        }
    }
}

impl std::error::Error for SubtotalError {}

/// A shopping cart: ISBNs with quantities, kept in the order each ISBN was
/// first added.
///
/// Every line has a quantity of at least 1, and the total number of copies
/// ([`Cart::item_count`]) always fits in a `u32`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cart {
    lines: Vec<CartLine>,
}

impl Cart {
    pub fn new() -> Cart {
        Cart::default()
    }

    /// Adds `quantity` copies of `isbn`. If the ISBN is already in the cart its
    /// quantity is increased and it keeps its position; otherwise a new line is
    /// appended. Adding 0 copies does nothing.
    ///
    /// Fails, leaving the cart unchanged, if the total number of copies in the
    /// cart would exceed `u32::MAX`.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) -> Result<(), QuantityOverflow> {
        if quantity == 0 {
            return Ok(());
        }
        self.item_count()
            .checked_add(quantity)
            .ok_or(QuantityOverflow)?;
        match self.lines.iter_mut().find(|line| line.isbn == isbn) {
            // Cannot overflow: this line's quantity is at most item_count().
            Some(line) => line.quantity += quantity,
            None => self.lines.push(CartLine { isbn, quantity }),
        }
        Ok(())
    }

    /// Removes `isbn` from the cart entirely, returning whether it was there.
    /// If it is added again later it goes to the end of [`Cart::lines`].
    pub fn remove(&mut self, isbn: &Isbn) -> bool {
        let before = self.lines.len();
        self.lines.retain(|line| &line.isbn != isbn);
        self.lines.len() != before
    }

    /// Total number of copies across all lines.
    pub fn item_count(&self) -> u32 {
        // Cannot overflow: `add` maintains this invariant.
        self.lines.iter().map(|line| line.quantity).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The cart's lines in the order their ISBNs were first added.
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &CartLine> {
        self.lines.iter()
    }

    /// Sum of price × quantity over all lines, using prices from `catalog`.
    ///
    /// If several ISBNs are missing from the catalog, the first one in
    /// [`Cart::lines`] order is reported. An empty cart has a subtotal of 0.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let mut total: u64 = 0;
        for line in &self.lines {
            let book = catalog
                .get(&line.isbn)
                .ok_or_else(|| SubtotalError::UnknownIsbn(line.isbn.clone()))?;
            total = book
                .price_cents()
                .checked_mul(u64::from(line.quantity))
                .and_then(|cost| total.checked_add(cost))
                .ok_or(SubtotalError::Overflow)?;
        }
        Ok(total)
    }
}
