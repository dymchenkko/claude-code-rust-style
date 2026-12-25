//! Discount rules.

use std::backtrace::Backtrace;
use std::fmt;

use crate::{Cart, Catalog};

/// A rule that takes some amount off the price of a cart.
///
/// Implement this trait to define your own kind of discount, then register it
/// with [`PriceCalculator::add_discount`](crate::PriceCalculator::add_discount).
///
/// # Contract
///
/// [`discount_cents`](Self::discount_cents) returns how many cents the
/// discount takes off the cart, or `0` if it does not apply. It should not
/// panic. The [`PriceCalculator`](crate::PriceCalculator) only consults
/// discounts after [`Cart::subtotal_cents`] has succeeded, so every ISBN in the
/// cart is then in the catalog. A discount larger than the subtotal is capped
/// at the subtotal, so the total never goes below zero.
///
/// # Examples
///
/// A discount that takes a flat amount off any non-empty cart:
///
/// ```
/// use bookshop::{Cart, Catalog, Discount, Isbn, PriceCalculator};
///
/// struct FlatOff(u64);
///
/// impl Discount for FlatOff {
///     fn discount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
///         if cart.is_empty() { 0 } else { self.0 }
///     }
/// }
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Title", "Author", 2_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 1)?;
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(FlatOff(500));
/// assert_eq!(calculator.total_cents(&cart, &catalog)?, 1_500);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub trait Discount {
    /// Returns how many cents this discount takes off `cart`, using prices
    /// from `catalog`. Returns `0` if the discount does not apply.
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// Returns `floor(amount * percent / 100)`, saturating at `u64::MAX`.
fn percent_of(amount: u128, percent: u8) -> u64 {
    let off = amount * u128::from(percent) / 100;
    u64::try_from(off).unwrap_or(u64::MAX)
}

/// Checks that `percent` is at most 100.
fn check_percent(percent: u8) -> Result<u8, InvalidPercentError> {
    if percent <= 100 {
        Ok(percent)
    } else {
        Err(InvalidPercentError::new(percent))
    }
}

/// Takes a percentage off every copy of books by one author.
///
/// The author must match [`Book::author`](crate::Book::author) exactly
/// (case-sensitive, no whitespace normalization), as with
/// [`Catalog::books_by`].
///
/// The discount is `percent`% of the combined price of all the author's copies
/// in the cart, rounded down to a whole cent.
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, Cart, Catalog, Discount, Isbn};
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Title", "Jane Doe", 999)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 3)?;
///
/// let discount = AuthorDiscount::new("Jane Doe", 10)?;
/// assert_eq!(discount.discount_cents(&cart, &catalog), 299); // 10% of 2_997, rounded down
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// Creates a discount of `percent`% on books by `author`.
    ///
    /// # Errors
    ///
    /// Returns an [`InvalidPercentError`] if `percent` is greater than 100.
    pub fn new(author: impl Into<String>, percent: u8) -> Result<Self, InvalidPercentError> {
        Ok(Self {
            author: author.into(),
            percent: check_percent(percent)?,
        })
    }

    /// Returns the author this discount applies to.
    #[must_use]
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Returns the percentage taken off.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for AuthorDiscount {
    /// ISBNs in the cart that are not in the catalog are ignored.
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        let author_total: u128 = cart
            .lines()
            .filter_map(|line| {
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author)
                    .then(|| u128::from(book.price_cents()) * u128::from(line.quantity()))
            })
            .sum();
        percent_of(author_total, self.percent)
    }
}

/// Takes a percentage off the whole subtotal when the cart holds at least a
/// minimum number of copies.
///
/// The discount is `percent`% of [`Cart::subtotal_cents`], rounded down to a
/// whole cent, if [`Cart::item_count`] is at least `min_items`.
///
/// # Examples
///
/// ```
/// use bookshop::{BulkDiscount, Cart, Catalog, Discount, Isbn};
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Title", "Author", 1_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 4)?;
///
/// let discount = BulkDiscount::new(5, 20)?;
/// assert_eq!(discount.discount_cents(&cart, &catalog), 0);
/// cart.add(isbn, 1)?;
/// assert_eq!(discount.discount_cents(&cart, &catalog), 1_000);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Creates a discount of `percent`% on carts with at least `min_items`
    /// copies.
    ///
    /// # Errors
    ///
    /// Returns an [`InvalidPercentError`] if `percent` is greater than 100.
    pub fn new(min_items: u32, percent: u8) -> Result<Self, InvalidPercentError> {
        Ok(Self {
            min_items,
            percent: check_percent(percent)?,
        })
    }

    /// Returns the minimum number of copies for the discount to apply.
    #[must_use]
    pub fn min_items(&self) -> u32 {
        self.min_items
    }

    /// Returns the percentage taken off.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for BulkDiscount {
    /// Returns `0` if the subtotal cannot be computed.
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        cart.subtotal_cents(catalog)
            .map_or(0, |subtotal| percent_of(u128::from(subtotal), self.percent))
    }
}

/// An error returned when a discount percentage is greater than 100.
#[derive(Debug)]
pub struct InvalidPercentError {
    percent: u8,
    backtrace: Backtrace,
}

impl InvalidPercentError {
    fn new(percent: u8) -> Self {
        Self {
            percent,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the rejected percentage.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for InvalidPercentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "discount of {}% is invalid: must be at most 100%",
            self.percent
        )
    }
}

impl std::error::Error for InvalidPercentError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Isbn;

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9780000000002";

    // A by Jane (999), B by John (1000), C by Jane (1).
    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Jane", 999).unwrap();
        catalog.add(isbn(B), "B", "John", 1_000).unwrap();
        catalog.add(isbn(C), "C", "Jane", 1).unwrap();
        catalog
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, qty) in items {
            cart.add(isbn(text), qty).unwrap();
        }
        cart
    }

    #[test]
    fn percent_above_100_is_rejected() {
        let err = AuthorDiscount::new("Jane", 101).unwrap_err();
        assert_eq!(err.percent(), 101);
        assert!(err.to_string().contains("101%"));
        assert_eq!(BulkDiscount::new(1, 255).unwrap_err().percent(), 255);
        assert!(AuthorDiscount::new("Jane", 100).is_ok());
        assert!(BulkDiscount::new(1, 0).is_ok());
    }

    #[test]
    fn author_discount_covers_only_that_authors_copies() {
        let d = AuthorDiscount::new("Jane", 50).unwrap();
        let cart = cart(&[(A, 2), (B, 5), (C, 4)]);
        // Jane: 2 * 999 + 4 * 1 = 2_002; 50% = 1_001.
        assert_eq!(d.discount_cents(&cart, &catalog()), 1_001);
    }

    #[test]
    fn author_discount_rounds_down() {
        let d = AuthorDiscount::new("Jane", 10).unwrap();
        // 10% of 999 = 99.9 -> 99.
        assert_eq!(d.discount_cents(&cart(&[(A, 1)]), &catalog()), 99);
        // 10% of 1 = 0.1 -> 0.
        assert_eq!(d.discount_cents(&cart(&[(C, 1)]), &catalog()), 0);
    }

    #[test]
    fn author_discount_does_not_apply_to_others() {
        let d = AuthorDiscount::new("jane", 50).unwrap();
        assert_eq!(d.discount_cents(&cart(&[(A, 1), (B, 1)]), &catalog()), 0);
        let d = AuthorDiscount::new("Nobody", 50).unwrap();
        assert_eq!(d.discount_cents(&cart(&[(A, 1)]), &catalog()), 0);
        assert_eq!(d.discount_cents(&Cart::new(), &catalog()), 0);
    }

    #[test]
    fn author_discount_ignores_unknown_isbns() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Jane", 1_000).unwrap();
        let d = AuthorDiscount::new("Jane", 10).unwrap();
        assert_eq!(d.discount_cents(&cart(&[(A, 1), (B, 1)]), &catalog), 100);
    }

    #[test]
    fn author_discount_handles_huge_amounts() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Jane", u64::MAX).unwrap();
        let d = AuthorDiscount::new("Jane", 100).unwrap();
        assert_eq!(d.discount_cents(&cart(&[(A, 1)]), &catalog), u64::MAX);
        let d = AuthorDiscount::new("Jane", 50).unwrap();
        assert_eq!(d.discount_cents(&cart(&[(A, 1)]), &catalog), u64::MAX / 2);
    }

    #[test]
    fn bulk_discount_requires_min_items() {
        let d = BulkDiscount::new(5, 10).unwrap();
        let catalog = catalog();
        assert_eq!(d.discount_cents(&cart(&[(A, 2), (B, 2)]), &catalog), 0);
        // Subtotal: 2 * 999 + 2 * 1_000 + 1 = 3_999; 10% = 399.9 -> 399.
        assert_eq!(
            d.discount_cents(&cart(&[(A, 2), (B, 2), (C, 1)]), &catalog),
            399
        );
    }

    #[test]
    fn bulk_discount_with_zero_min_applies_to_any_cart() {
        let d = BulkDiscount::new(0, 25).unwrap();
        assert_eq!(d.discount_cents(&Cart::new(), &catalog()), 0);
        assert_eq!(d.discount_cents(&cart(&[(B, 1)]), &catalog()), 250);
    }

    #[test]
    fn bulk_discount_is_zero_when_subtotal_fails() {
        let d = BulkDiscount::new(1, 50).unwrap();
        assert_eq!(d.discount_cents(&cart(&[(A, 1)]), &Catalog::new()), 0);
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<AuthorDiscount>();
        assert_send_sync::<BulkDiscount>();
        assert_send_sync::<InvalidPercentError>();
    }
}
