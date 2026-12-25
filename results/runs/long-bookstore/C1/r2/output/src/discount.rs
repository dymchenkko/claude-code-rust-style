//! Discounts and the calculation of cart totals.
//!
//! Implement [`Discount`] to define a new kind of discount, and register it
//! with a [`PriceCalculator`] alongside the built-in [`AuthorDiscount`] and
//! [`BulkDiscount`].

use std::error::Error;
use std::fmt;

use crate::cart::{Cart, SubtotalError};
use crate::catalog::Catalog;

/// A rule that takes an amount off the price of a cart.
///
/// Discounts must be `Send + Sync` so that a [`PriceCalculator`], and a
/// [`Bookstore`](crate::Bookstore) holding one, can be shared between threads.
/// A discount that needs mutable state should guard it with a lock or use
/// atomics.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Discount};
///
/// /// Takes a flat 500 cents off any non-empty cart.
/// struct FlatDiscount;
///
/// impl Discount for FlatDiscount {
///     fn discount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
///         if cart.item_count() > 0 { 500 } else { 0 }
///     }
/// }
/// ```
pub trait Discount: Send + Sync {
    /// Returns how many cents this discount takes off `cart`, or 0 if it
    /// does not apply.
    ///
    /// When called by [`PriceCalculator`], every ISBN in `cart` is in
    /// `catalog`, and the cart subtotal fits in a `u64`. A return value larger
    /// than the subtotal is treated as the subtotal.
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// Returns `percent`% of `amount`, rounded down, saturating at `u64::MAX`.
fn percent_of(amount: u128, percent: u8) -> u64 {
    let discount = amount * u128::from(percent) / 100;
    u64::try_from(discount).unwrap_or(u64::MAX)
}

/// Checks that `percent` is at most 100.
fn validate_percent(percent: u8) -> Result<u8, InvalidPercentError> {
    if percent > 100 {
        return Err(InvalidPercentError { percent });
    }
    Ok(percent)
}

/// Takes a percentage off every copy of books by one author.
///
/// The percentage is applied to the combined price of all such copies in the
/// cart, and the result is rounded down to whole cents. The author must match
/// exactly, as in [`Catalog::books_by`]. ISBNs that are not in the catalog
/// are ignored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// Creates a discount of `percent`% on books by `author`.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidPercentError`] if `percent` is greater than 100.
    pub fn new(author: impl Into<String>, percent: u8) -> Result<Self, InvalidPercentError> {
        Ok(Self {
            author: author.into(),
            percent: validate_percent(percent)?,
        })
    }

    /// Returns the author this discount applies to.
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Returns the percentage taken off.
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for AuthorDiscount {
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        let author_total: u128 = cart
            .lines()
            .iter()
            .filter_map(|line| {
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author)
                    .then(|| u128::from(book.price_cents()) * u128::from(line.quantity()))
            })
            .sum();
        percent_of(author_total, self.percent)
    }
}

/// Takes a percentage off the whole subtotal of a cart with enough copies.
///
/// The discount is rounded down to whole cents. It does not apply if the
/// subtotal cannot be computed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Creates a discount of `percent`% on carts holding at least `min_items`
    /// copies in total.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidPercentError`] if `percent` is greater than 100.
    pub fn new(min_items: u32, percent: u8) -> Result<Self, InvalidPercentError> {
        Ok(Self {
            min_items,
            percent: validate_percent(percent)?,
        })
    }

    /// Returns the minimum number of copies for the discount to apply.
    pub fn min_items(&self) -> u32 {
        self.min_items
    }

    /// Returns the percentage taken off.
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for BulkDiscount {
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        match cart.subtotal_cents(catalog) {
            Ok(subtotal) => percent_of(u128::from(subtotal), self.percent),
            Err(_) => 0,
        }
    }
}

/// The error returned when a discount percentage is greater than 100.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidPercentError {
    percent: u8,
}

impl InvalidPercentError {
    /// Returns the rejected percentage.
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl fmt::Display for InvalidPercentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "discount percent must be at most 100, got {}",
            self.percent
        )
    }
}

impl Error for InvalidPercentError {}

/// Computes cart totals after applying the best available discount.
///
/// Discounts do not stack: only the single largest one is applied.
///
/// # Examples
///
/// ```
/// use bookshop::{BulkDiscount, Cart, Catalog, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Title", "Author", 1000).unwrap();
/// let mut cart = Cart::new();
/// cart.add(isbn, 5).unwrap();
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(BulkDiscount::new(5, 10).unwrap());
/// assert_eq!(calculator.total_cents(&cart, &catalog), Ok(4500));
/// ```
#[derive(Default)]
pub struct PriceCalculator {
    discounts: Vec<Box<dyn Discount>>,
}

impl PriceCalculator {
    /// Creates a calculator with no discounts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a discount to be considered by [`Self::total_cents`].
    pub fn add_discount(&mut self, discount: impl Discount + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// Returns the cart subtotal minus the largest applicable discount.
    ///
    /// A discount larger than the subtotal reduces the total to 0.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if the cart subtotal cannot be computed;
    /// see [`Cart::subtotal_cents`]. Discounts are not consulted in that case.
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        let best_discount = self
            .discounts
            .iter()
            .map(|discount| discount.discount_cents(cart, catalog))
            .max()
            .unwrap_or(0);
        Ok(subtotal.saturating_sub(best_discount))
    }
}

impl fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PriceCalculator")
            .field("discount_count", &self.discounts.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::isbn::Isbn;

    const ISBN_A: &str = "978-0-306-40615-7";
    const ISBN_B: &str = "978-3-16-148410-0";
    const ISBN_C: &str = "979-10-90636-07-1";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    /// Returns a catalog where A and B are by Ada Smith and C by Bo Jones.
    fn test_catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Ada Smith", 1000).unwrap();
        catalog.add(isbn(ISBN_B), "B", "Ada Smith", 999).unwrap();
        catalog.add(isbn(ISBN_C), "C", "Bo Jones", 2000).unwrap();
        catalog
    }

    fn cart_with(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in items {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    /// A user-defined discount: a fixed amount off carts over a threshold.
    struct ThresholdDiscount {
        threshold_cents: u64,
        amount_cents: u64,
    }

    impl Discount for ThresholdDiscount {
        fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
            match cart.subtotal_cents(catalog) {
                Ok(subtotal) if subtotal >= self.threshold_cents => self.amount_cents,
                _ => 0,
            }
        }
    }

    #[test]
    fn percent_above_100_is_rejected() {
        assert_eq!(
            AuthorDiscount::new("Ada Smith", 101),
            Err(InvalidPercentError { percent: 101 })
        );
        assert_eq!(
            BulkDiscount::new(1, 255),
            Err(InvalidPercentError { percent: 255 })
        );
        assert!(AuthorDiscount::new("Ada Smith", 100).is_ok());
        assert!(BulkDiscount::new(1, 0).is_ok());
    }

    #[test]
    fn author_discount_applies_to_all_copies_by_author() {
        let catalog = test_catalog();
        let cart = cart_with(&[(ISBN_A, 2), (ISBN_B, 1), (ISBN_C, 3)]);
        let discount = AuthorDiscount::new("Ada Smith", 10).unwrap();
        // 10% of 2 * 1000 + 999 = 2999 is 299.9, rounded down.
        assert_eq!(discount.discount_cents(&cart, &catalog), 299);
    }

    #[test]
    fn author_discount_is_zero_without_matching_books() {
        let catalog = test_catalog();
        let cart = cart_with(&[(ISBN_C, 1)]);
        let discount = AuthorDiscount::new("Ada Smith", 50).unwrap();
        assert_eq!(discount.discount_cents(&cart, &catalog), 0);
        let discount = AuthorDiscount::new("bo jones", 50).unwrap();
        assert_eq!(discount.discount_cents(&cart, &catalog), 0);
    }

    #[test]
    fn author_discount_ignores_unknown_isbns() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Ada Smith", 1000).unwrap();
        let cart = cart_with(&[(ISBN_A, 1), (ISBN_B, 1)]);
        let discount = AuthorDiscount::new("Ada Smith", 20).unwrap();
        assert_eq!(discount.discount_cents(&cart, &catalog), 200);
    }

    #[test]
    fn bulk_discount_applies_at_min_items() {
        let catalog = test_catalog();
        let discount = BulkDiscount::new(3, 15).unwrap();

        let cart = cart_with(&[(ISBN_A, 1), (ISBN_B, 1)]);
        assert_eq!(discount.discount_cents(&cart, &catalog), 0);

        // 15% of 1000 + 999 + 2000 = 3999 is 599.85, rounded down.
        let cart = cart_with(&[(ISBN_A, 1), (ISBN_B, 1), (ISBN_C, 1)]);
        assert_eq!(discount.discount_cents(&cart, &catalog), 599);
    }

    #[test]
    fn bulk_discount_is_zero_when_subtotal_fails() {
        let catalog = test_catalog();
        let mut cart = cart_with(&[(ISBN_A, 5)]);
        cart.add(isbn("978-1-4028-9462-6"), 1).unwrap();
        let discount = BulkDiscount::new(1, 50).unwrap();
        assert_eq!(discount.discount_cents(&cart, &catalog), 0);
    }

    #[test]
    fn total_without_discounts_is_subtotal() {
        let catalog = test_catalog();
        let cart = cart_with(&[(ISBN_A, 2), (ISBN_C, 1)]);
        assert_eq!(
            PriceCalculator::new().total_cents(&cart, &catalog),
            Ok(4000)
        );
    }

    #[test]
    fn total_applies_only_largest_discount() {
        let catalog = test_catalog();
        // Subtotal: 2 * 1000 + 999 + 2000 = 4999.
        let cart = cart_with(&[(ISBN_A, 2), (ISBN_B, 1), (ISBN_C, 1)]);

        let mut calculator = PriceCalculator::new();
        // 20% of 2999 = 599.
        calculator.add_discount(AuthorDiscount::new("Ada Smith", 20).unwrap());
        // 10% of 4999 = 499.
        calculator.add_discount(BulkDiscount::new(4, 10).unwrap());
        // Does not apply: needs 10 copies.
        calculator.add_discount(BulkDiscount::new(10, 50).unwrap());

        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(4999 - 599));
    }

    #[test]
    fn total_supports_user_defined_discount() {
        let catalog = test_catalog();
        let cart = cart_with(&[(ISBN_C, 3)]);

        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(3, 5).unwrap());
        calculator.add_discount(ThresholdDiscount {
            threshold_cents: 5000,
            amount_cents: 750,
        });
        // The user-defined 750 beats 5% of 6000 = 300.
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(6000 - 750));

        // Below the threshold, the bulk discount wins.
        let cart = cart_with(&[(ISBN_A, 3)]);
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(3000 - 150));
    }

    #[test]
    fn total_never_goes_below_zero() {
        let catalog = test_catalog();
        let cart = cart_with(&[(ISBN_A, 1)]);
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(ThresholdDiscount {
            threshold_cents: 0,
            amount_cents: 5000,
        });
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(0));
    }

    #[test]
    fn total_with_full_discount_is_zero() {
        let catalog = test_catalog();
        let cart = cart_with(&[(ISBN_A, 1), (ISBN_B, 1)]);
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(AuthorDiscount::new("Ada Smith", 100).unwrap());
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(0));
    }

    #[test]
    fn total_of_empty_cart_is_zero() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(0, 50).unwrap());
        assert_eq!(calculator.total_cents(&Cart::new(), &test_catalog()), Ok(0));
    }

    #[test]
    fn total_reports_unknown_isbn() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Ada Smith", 1000).unwrap();
        let cart = cart_with(&[(ISBN_A, 1), (ISBN_B, 1)]);
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(AuthorDiscount::new("Ada Smith", 10).unwrap());
        assert_eq!(
            calculator.total_cents(&cart, &catalog),
            Err(SubtotalError::UnknownIsbn(isbn(ISBN_B)))
        );
    }

    #[test]
    fn percent_of_large_amounts_does_not_overflow() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "A", "Ada Smith", u64::MAX)
            .unwrap();
        let cart = cart_with(&[(ISBN_A, 1)]);
        let discount = AuthorDiscount::new("Ada Smith", 100).unwrap();
        assert_eq!(discount.discount_cents(&cart, &catalog), u64::MAX);
        let discount = BulkDiscount::new(1, 50).unwrap();
        assert_eq!(discount.discount_cents(&cart, &catalog), u64::MAX / 2);
    }

    #[test]
    fn invalid_percent_error_has_readable_message() {
        assert_eq!(
            InvalidPercentError { percent: 150 }.to_string(),
            "discount percent must be at most 100, got 150"
        );
    }
}
