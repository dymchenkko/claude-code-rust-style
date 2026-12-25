//! Discounts and final price calculation.

use std::error::Error;
use std::fmt;

use crate::cart::{Cart, CartError};
use crate::catalog::Catalog;

/// A rule that takes money off a cart's price.
///
/// Implement this trait to define new kinds of discount, then register them
/// with [`PriceCalculator::add_discount`].
///
/// Implementations must be [`Send`] and [`Sync`] so that a
/// [`PriceCalculator`] can be shared between threads.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Discount};
///
/// /// Takes a flat 100 cents off any non-empty cart.
/// struct DollarOff;
///
/// impl Discount for DollarOff {
///     fn discount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
///         if cart.is_empty() { 0 } else { 100 }
///     }
/// }
/// ```
pub trait Discount: Send + Sync {
    /// Returns how many cents this discount takes off `cart`, or 0 if it
    /// does not apply.
    ///
    /// [`PriceCalculator`] only calls this for carts whose subtotal is valid:
    /// every ISBN in `cart` is in `catalog`, and the subtotal fits in a
    /// `u64`. Returning more than the subtotal is allowed; the calculator
    /// never lowers a total below zero.
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// Takes a percentage off every copy of books by one author.
///
/// The discount on each copy is rounded down to a whole cent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// Creates a discount of `percent`% off each copy of books whose author
    /// is exactly `author` (case-sensitive, as in [`Catalog::books_by`]).
    ///
    /// # Errors
    ///
    /// Returns [`DiscountError::InvalidPercent`] if `percent` is over 100.
    pub fn new(author: impl Into<String>, percent: u8) -> Result<Self, DiscountError> {
        Ok(Self { author: author.into(), percent: check_percent(percent)? })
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
        cart.lines()
            .iter()
            .filter_map(|line| {
                // ISBNs missing from the catalog have no author, so they get
                // no discount.
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author).then(|| {
                    percent_of(book.price_cents(), self.percent)
                        .saturating_mul(u64::from(line.quantity()))
                })
            })
            .fold(0, u64::saturating_add)
    }
}

/// Takes a percentage off the whole subtotal when a cart holds enough copies.
///
/// The discount is rounded down to a whole cent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Creates a discount of `percent`% off the subtotal of any cart with at
    /// least `min_items` copies in total (see [`Cart::item_count`]).
    ///
    /// # Errors
    ///
    /// Returns [`DiscountError::InvalidPercent`] if `percent` is over 100.
    pub fn new(min_items: u32, percent: u8) -> Result<Self, DiscountError> {
        Ok(Self { min_items, percent: check_percent(percent)? })
    }

    /// Returns the number of copies a cart needs for this discount to apply.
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
        // An invalid subtotal never reaches here via `PriceCalculator`; for
        // direct callers, no discount is the safe answer.
        cart.subtotal_cents(catalog).map_or(0, |subtotal| percent_of(subtotal, self.percent))
    }
}

/// Returns `percent`% of `cents`, rounded down.
fn percent_of(cents: u64, percent: u8) -> u64 {
    let result = u128::from(cents) * u128::from(percent) / 100;
    // Cannot fail when `percent <= 100`, which constructors enforce.
    u64::try_from(result).unwrap_or(u64::MAX)
}

fn check_percent(percent: u8) -> Result<u8, DiscountError> {
    if percent > 100 { Err(DiscountError::InvalidPercent(percent)) } else { Ok(percent) }
}

/// An error from creating a discount.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DiscountError {
    /// The percentage was over 100.
    InvalidPercent(u8),
}

impl fmt::Display for DiscountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPercent(percent) => {
                write!(f, "discount percent must be at most 100, got {percent}")
            }
        }
    }
}

impl Error for DiscountError {}

/// Computes what a customer pays for a cart, after discounts.
///
/// Discounts do not stack: only the single largest applicable discount is
/// taken off.
#[derive(Default)]
pub struct PriceCalculator {
    discounts: Vec<Box<dyn Discount>>,
}

impl PriceCalculator {
    /// Creates a calculator with no discounts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a discount, built-in or user-defined.
    pub fn add_discount(&mut self, discount: impl Discount + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// Returns the largest discount that applies to `cart`, in cents, capped
    /// at the subtotal. Returns 0 if no discount applies.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Cart::subtotal_cents`].
    pub fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, CartError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(self.best_discount(cart, catalog, subtotal))
    }

    /// Returns the cart's subtotal minus the largest applicable discount.
    ///
    /// The total is never below zero, even if a discount exceeds the
    /// subtotal.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Cart::subtotal_cents`].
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
    /// cart.add(isbn, 3).unwrap();
    ///
    /// let mut calculator = PriceCalculator::new();
    /// calculator.add_discount(BulkDiscount::new(3, 10).unwrap());
    /// assert_eq!(calculator.total_cents(&cart, &catalog), Ok(2700));
    /// ```
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, CartError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(subtotal - self.best_discount(cart, catalog, subtotal))
    }

    /// Returns the largest discount, capped at `subtotal`. The caller must
    /// have checked that `cart`'s subtotal is valid.
    fn best_discount(&self, cart: &Cart, catalog: &Catalog, subtotal: u64) -> u64 {
        self.discounts
            .iter()
            .map(|discount| discount.discount_cents(cart, catalog))
            .max()
            .unwrap_or(0)
            .min(subtotal)
    }
}

impl fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Discounts are not required to implement `Debug`.
        f.debug_struct("PriceCalculator").field("discounts", &self.discounts.len()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isbn::Isbn;

    const DUNE: &str = "9780306406157";
    const EMMA: &str = "9780000000002";
    const MESSIAH: &str = "9791234567896";
    const UNKNOWN: &str = "9781234567897";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    /// Dune and Dune Messiah by Frank Herbert, Emma by Jane Austen.
    fn test_catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(DUNE), "Dune", "Frank Herbert", 1250).unwrap();
        catalog.add(isbn(EMMA), "Emma", "Jane Austen", 800).unwrap();
        catalog.add(isbn(MESSIAH), "Dune Messiah", "Frank Herbert", 999).unwrap();
        catalog
    }

    fn cart_of(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in items {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    /// A user-defined discount: a flat amount off once the subtotal reaches
    /// a threshold.
    struct SpendAndSave {
        threshold_cents: u64,
        off_cents: u64,
    }

    impl Discount for SpendAndSave {
        fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
            match cart.subtotal_cents(catalog) {
                Ok(subtotal) if subtotal >= self.threshold_cents => self.off_cents,
                _ => 0,
            }
        }
    }

    #[test]
    fn author_discount_applies_to_every_copy_by_author() {
        let catalog = test_catalog();
        let cart = cart_of(&[(DUNE, 2), (EMMA, 1), (MESSIAH, 1)]);
        let discount = AuthorDiscount::new("Frank Herbert", 10).unwrap();
        // 10% of 1250 is 125 per copy; 10% of 999 is 99.9, rounded to 99.
        assert_eq!(discount.discount_cents(&cart, &catalog), 2 * 125 + 99);
    }

    #[test]
    fn author_discount_rounds_down_per_copy() {
        let catalog = test_catalog();
        // 10% of 999 is 99.9 per copy, rounded to 99, times 10 copies. (Not
        // 999, which rounding the line total would give.)
        let cart = cart_of(&[(MESSIAH, 10)]);
        let discount = AuthorDiscount::new("Frank Herbert", 10).unwrap();
        assert_eq!(discount.discount_cents(&cart, &catalog), 990);
    }

    #[test]
    fn author_discount_is_zero_without_matching_books() {
        let catalog = test_catalog();
        let cart = cart_of(&[(EMMA, 3)]);
        assert_eq!(
            AuthorDiscount::new("Frank Herbert", 50).unwrap().discount_cents(&cart, &catalog),
            0
        );
        // Matching is exact, like `Catalog::books_by`.
        let cart = cart_of(&[(DUNE, 1)]);
        assert_eq!(
            AuthorDiscount::new("frank herbert", 50).unwrap().discount_cents(&cart, &catalog),
            0
        );
    }

    #[test]
    fn author_discount_ignores_isbns_missing_from_catalog() {
        let catalog = test_catalog();
        let cart = cart_of(&[(DUNE, 1), (UNKNOWN, 1)]);
        let discount = AuthorDiscount::new("Frank Herbert", 10).unwrap();
        assert_eq!(discount.discount_cents(&cart, &catalog), 125);
    }

    #[test]
    fn bulk_discount_applies_at_threshold() {
        let catalog = test_catalog();
        let discount = BulkDiscount::new(3, 10).unwrap();

        let cart = cart_of(&[(DUNE, 1), (EMMA, 1)]);
        assert_eq!(discount.discount_cents(&cart, &catalog), 0);

        // Subtotal 1250 + 800 + 999 = 3049; 10% is 304.9, rounded to 304.
        let cart = cart_of(&[(DUNE, 1), (EMMA, 1), (MESSIAH, 1)]);
        assert_eq!(discount.discount_cents(&cart, &catalog), 304);
    }

    #[test]
    fn bulk_discount_counts_copies_not_lines() {
        let catalog = test_catalog();
        let cart = cart_of(&[(EMMA, 5)]);
        assert_eq!(BulkDiscount::new(5, 20).unwrap().discount_cents(&cart, &catalog), 800);
    }

    #[test]
    fn bulk_discount_with_invalid_subtotal_is_zero() {
        let cart = cart_of(&[(UNKNOWN, 5)]);
        let discount = BulkDiscount::new(1, 10).unwrap();
        assert_eq!(discount.discount_cents(&cart, &test_catalog()), 0);
    }

    #[test]
    fn percentages_over_100_are_rejected() {
        assert_eq!(AuthorDiscount::new("A", 101), Err(DiscountError::InvalidPercent(101)));
        assert_eq!(BulkDiscount::new(1, 255), Err(DiscountError::InvalidPercent(255)));
        assert!(AuthorDiscount::new("A", 100).is_ok());
        assert!(BulkDiscount::new(1, 0).is_ok());
        assert_eq!(
            DiscountError::InvalidPercent(101).to_string(),
            "discount percent must be at most 100, got 101"
        );
    }

    #[test]
    fn full_discount_makes_total_zero() {
        let catalog = test_catalog();
        let cart = cart_of(&[(DUNE, 2)]);
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(AuthorDiscount::new("Frank Herbert", 100).unwrap());
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(0));
    }

    #[test]
    fn percent_of_handles_largest_prices() {
        assert_eq!(percent_of(u64::MAX, 100), u64::MAX);
        assert_eq!(percent_of(u64::MAX, 50), u64::MAX / 2);
    }

    #[test]
    fn calculator_without_discounts_charges_subtotal() {
        let catalog = test_catalog();
        let cart = cart_of(&[(DUNE, 2), (EMMA, 1)]);
        let calculator = PriceCalculator::new();
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(3300));
        assert_eq!(calculator.discount_cents(&cart, &catalog), Ok(0));
    }

    #[test]
    fn calculator_applies_only_largest_discount() {
        let catalog = test_catalog();
        // Subtotal 2 * 1250 + 800 = 3300.
        let cart = cart_of(&[(DUNE, 2), (EMMA, 1)]);
        let mut calculator = PriceCalculator::new();
        // 20% of 2 * 1250 = 500.
        calculator.add_discount(AuthorDiscount::new("Frank Herbert", 20).unwrap());
        // 10% of 3300 = 330.
        calculator.add_discount(BulkDiscount::new(3, 10).unwrap());
        // 10% of 800 = 80.
        calculator.add_discount(AuthorDiscount::new("Jane Austen", 10).unwrap());

        assert_eq!(calculator.discount_cents(&cart, &catalog), Ok(500));
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(2800));
    }

    #[test]
    fn calculator_ignores_inapplicable_discounts() {
        let catalog = test_catalog();
        let cart = cart_of(&[(EMMA, 1)]);
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(AuthorDiscount::new("Frank Herbert", 50).unwrap());
        calculator.add_discount(BulkDiscount::new(2, 50).unwrap());
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(800));
    }

    #[test]
    fn calculator_accepts_user_defined_discount() {
        let catalog = test_catalog();
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(SpendAndSave { threshold_cents: 3000, off_cents: 700 });
        calculator.add_discount(BulkDiscount::new(3, 10).unwrap());

        // Subtotal 3300: the custom 700 off beats the bulk 330 off.
        let cart = cart_of(&[(DUNE, 2), (EMMA, 1)]);
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(2600));

        // Subtotal 2500, below the custom threshold; nothing else applies.
        let cart = cart_of(&[(DUNE, 2)]);
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(2500));
    }

    #[test]
    fn calculator_never_goes_below_zero() {
        let catalog = test_catalog();
        let cart = cart_of(&[(EMMA, 1)]);
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(SpendAndSave { threshold_cents: 0, off_cents: 10_000 });
        assert_eq!(calculator.discount_cents(&cart, &catalog), Ok(800));
        assert_eq!(calculator.total_cents(&cart, &catalog), Ok(0));
    }

    #[test]
    fn calculator_handles_empty_cart() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(0, 50).unwrap());
        assert_eq!(calculator.total_cents(&Cart::new(), &test_catalog()), Ok(0));
    }

    #[test]
    fn calculator_reports_isbn_missing_from_catalog() {
        let catalog = test_catalog();
        let cart = cart_of(&[(DUNE, 1), (UNKNOWN, 1)]);
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(1, 10).unwrap());
        assert_eq!(
            calculator.total_cents(&cart, &catalog),
            Err(CartError::NotInCatalog(isbn(UNKNOWN)))
        );
        assert_eq!(
            calculator.discount_cents(&cart, &catalog),
            Err(CartError::NotInCatalog(isbn(UNKNOWN)))
        );
    }

    #[test]
    fn calculator_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<PriceCalculator>();
    }

    #[test]
    fn calculator_debug_shows_discount_count() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(1, 10).unwrap());
        assert_eq!(format!("{calculator:?}"), "PriceCalculator { discounts: 1 }");
    }
}
