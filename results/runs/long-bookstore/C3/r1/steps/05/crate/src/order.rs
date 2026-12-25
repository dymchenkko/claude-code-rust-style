//! Completed orders.

use crate::Isbn;

/// The books bought in a successful [`Inventory::checkout`](crate::Inventory::checkout).
///
/// An order lists each ISBN with the quantity bought, in the same order as
/// the lines of the cart it was created from. Orders are only created by
/// checkout.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Order {
    /// One entry per ISBN, quantities never zero.
    lines: Vec<(Isbn, u32)>,
    /// Sum of all quantities in `lines`.
    item_count: u32,
}

impl Order {
    /// Creates an order from cart lines, which must have unique ISBNs and non-zero quantities.
    pub(crate) fn new(lines: Vec<(Isbn, u32)>, item_count: u32) -> Self {
        Self { lines, item_count }
    }

    /// Returns each ISBN bought with its quantity, in cart order.
    #[must_use]
    pub fn lines(&self) -> impl ExactSizeIterator<Item = (&Isbn, u32)> + '_ {
        self.lines.iter().map(|(isbn, q)| (isbn, *q))
    }

    /// Returns the number of copies of `isbn` bought, or 0 if it is not in the order.
    #[must_use]
    pub fn quantity(&self, isbn: &Isbn) -> u32 {
        self.lines
            .iter()
            .find_map(|(i, q)| (i == isbn).then_some(*q))
            .unwrap_or(0)
    }

    /// Returns the total number of copies bought.
    #[must_use]
    pub fn item_count(&self) -> u32 {
        self.item_count
    }

    /// Returns `true` if the order contains no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}
