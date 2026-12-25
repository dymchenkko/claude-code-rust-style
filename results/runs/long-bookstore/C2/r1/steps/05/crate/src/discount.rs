//! Discounts and the price calculator.

use std::backtrace::Backtrace;
use std::fmt;

use crate::{Cart, Catalog, SubtotalError};

/// A rule that takes money off a cart.
///
/// Implement this trait to define your own kind of discount, then register it
/// with [`PriceCalculator::add_discount`].
///
/// # Contract for implementors
///
/// - Return the number of cents to take off. Return 0 if the discount does
///   not apply.
/// - When called by [`PriceCalculator::total_cents`], every ISBN in the cart
///   is guaranteed to be in the catalog, and the subtotal fits in a `u64`.
///   If you call a discount directly on a cart that does not meet these
///   conditions, it should not panic; returning 0 or ignoring unknown ISBNs
///   are both reasonable.
/// - Amounts larger than the cart's subtotal are allowed; the calculator
///   caps the discount at the subtotal so totals never go negative.
///
/// Discounts must be `Send + Sync` so that a [`PriceCalculator`] can be
/// shared between threads.
///
/// # Example
///
/// ```
/// use bookshop::{Cart, Catalog, Discount, PriceCalculator};
///
/// /// Takes a flat 5 dollars off any non-empty cart.
/// #[derive(Debug)]
/// struct FiveOff;
///
/// impl Discount for FiveOff {
///     fn discount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
///         if cart.is_empty() { 0 } else { 500 }
///     }
/// }
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(FiveOff);
/// ```
pub trait Discount: Send + Sync {
    /// Returns how many cents this discount takes off `cart`.
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// Computes `percent`% of `amount`, rounded down. `percent` must be at most 100.
fn percent_of(amount: u64, percent: u8) -> u64 {
    let cents = u128::from(amount) * u128::from(percent) / 100;
    // At most `amount` because `percent <= 100`.
    u64::try_from(cents).unwrap_or(amount)
}

/// Checks that a percentage is in `0..=100`.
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
/// (case-sensitive). The amount is rounded down to whole cents per copy:
/// 10% off a 999-cent book saves 99 cents per copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// Creates a discount of `percent`% off every copy by `author`.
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
    pub const fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for AuthorDiscount {
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        cart.lines()
            .filter_map(|line| {
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author)
                    .then(|| percent_of(book.price_cents(), self.percent))
                    .map(|per_copy| per_copy.saturating_mul(u64::from(line.quantity())))
            })
            .fold(0, u64::saturating_add)
    }
}

/// Takes a percentage off the whole subtotal when a cart has enough copies.
///
/// The discount applies when [`Cart::item_count`] is at least `min_items`,
/// and is rounded down to whole cents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Creates a discount of `percent`% off carts with at least `min_items` copies.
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
    pub const fn min_items(&self) -> u32 {
        self.min_items
    }

    /// Returns the percentage taken off.
    #[must_use]
    pub const fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for BulkDiscount {
    /// Returns 0 if the cart is too small, or if its subtotal cannot be computed.
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        cart.subtotal_cents(catalog)
            .map_or(0, |subtotal| percent_of(subtotal, self.percent))
    }
}

/// Computes cart totals after discounts.
///
/// Discounts do not stack: only the single largest applicable discount is
/// taken off.
///
/// # Example
///
/// ```
/// use bookshop::{BulkDiscount, Cart, Catalog, Isbn, PriceCalculator};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "A. Author", 1_000)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn, 3)?;
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(BulkDiscount::new(3, 10)?);
/// assert_eq!(calculator.total_cents(&cart, &catalog)?, 2_700);
/// # Ok(())
/// # }
/// ```
#[derive(Default)]
pub struct PriceCalculator {
    discounts: Vec<Box<dyn Discount>>,
}

impl PriceCalculator {
    /// Creates a calculator with no discounts.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            discounts: Vec::new(),
        }
    }

    /// Registers a discount, built-in or user-defined.
    pub fn add_discount(&mut self, discount: impl Discount + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// Returns the cart's subtotal minus the largest applicable discount.
    ///
    /// The discount is capped at the subtotal, so the total is never
    /// negative. With no discounts, this equals [`Cart::subtotal_cents`].
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if the subtotal cannot be computed; see
    /// [`Cart::subtotal_cents`]. Discounts are not consulted in that case.
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        let best = self
            .discounts
            .iter()
            .map(|discount| discount.discount_cents(cart, catalog))
            .max()
            .unwrap_or(0);
        Ok(subtotal - best.min(subtotal))
    }
}

impl fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PriceCalculator")
            .field("discounts", &self.discounts.len())
            .finish()
    }
}

/// A discount percentage was greater than 100.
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
    pub const fn percent(&self) -> u8 {
        self.percent
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub const fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for InvalidPercentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid discount percentage {}: must be at most 100",
            self.percent
        )
    }
}

impl std::error::Error for InvalidPercentError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Isbn;

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9780000000002";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    /// A: Ann, 999 cents. B: Ann, 2000 cents. C: Bob, 1500 cents.
    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Ann", 999).unwrap();
        catalog.add(isbn(B), "B", "Ann", 2_000).unwrap();
        catalog.add(isbn(C), "C", "Bob", 1_500).unwrap();
        catalog
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in items {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    #[test]
    fn percent_validation() {
        assert!(AuthorDiscount::new("Ann", 0).is_ok());
        assert!(AuthorDiscount::new("Ann", 100).is_ok());
        assert!(BulkDiscount::new(1, 100).is_ok());

        let err = AuthorDiscount::new("Ann", 101).unwrap_err();
        assert_eq!(err.percent(), 101);
        assert_eq!(
            err.to_string(),
            "invalid discount percentage 101: must be at most 100"
        );
        assert_eq!(BulkDiscount::new(1, 255).unwrap_err().percent(), 255);
    }

    #[test]
    fn accessors() {
        let author = AuthorDiscount::new(String::from("Ann"), 15).unwrap();
        assert_eq!((author.author(), author.percent()), ("Ann", 15));
        let bulk = BulkDiscount::new(4, 20).unwrap();
        assert_eq!((bulk.min_items(), bulk.percent()), (4, 20));
    }

    #[test]
    fn author_discount_applies_per_copy_rounding_down() {
        let discount = AuthorDiscount::new("Ann", 10).unwrap();
        // A: 99 per copy (99.9 rounded down) x 3; B: 200 x 1; C is by Bob.
        let cart = cart(&[(A, 3), (B, 1), (C, 2)]);
        assert_eq!(discount.discount_cents(&cart, &catalog()), 3 * 99 + 200);
    }

    #[test]
    fn author_discount_is_exact_match() {
        let cart = cart(&[(A, 1)]);
        for author in ["ann", "Ann ", "An", "Nobody"] {
            let discount = AuthorDiscount::new(author, 50).unwrap();
            assert_eq!(discount.discount_cents(&cart, &catalog()), 0, "{author}");
        }
    }

    #[test]
    fn author_discount_ignores_unknown_isbns() {
        let discount = AuthorDiscount::new("Ann", 50).unwrap();
        let cart = cart(&[(A, 1), ("9780000000019", 5)]);
        assert_eq!(discount.discount_cents(&cart, &catalog()), 499);
    }

    #[test]
    fn bulk_discount_threshold_and_rounding() {
        let discount = BulkDiscount::new(3, 15).unwrap();
        let catalog = catalog();

        // 2 copies: below threshold.
        assert_eq!(discount.discount_cents(&cart(&[(A, 2)]), &catalog), 0);
        // 3 copies across lines, subtotal 999 + 999 + 1500 = 3498; 15% = 524.7.
        let at_threshold = cart(&[(A, 2), (C, 1)]);
        assert_eq!(discount.discount_cents(&at_threshold, &catalog), 524);
    }

    #[test]
    fn bulk_discount_with_zero_minimum_applies_to_empty_cart() {
        let discount = BulkDiscount::new(0, 50).unwrap();
        assert_eq!(discount.discount_cents(&Cart::new(), &catalog()), 0);
    }

    #[test]
    fn bulk_discount_returns_zero_for_invalid_cart() {
        let discount = BulkDiscount::new(1, 50).unwrap();
        let cart = cart(&[(A, 1), ("9780000000019", 1)]);
        assert_eq!(discount.discount_cents(&cart, &catalog()), 0);
    }

    #[test]
    fn hundred_percent_on_huge_prices_does_not_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Ann", u64::MAX).unwrap();
        let cart = cart(&[(A, 1)]);
        let author = AuthorDiscount::new("Ann", 100).unwrap();
        let bulk = BulkDiscount::new(1, 100).unwrap();
        assert_eq!(author.discount_cents(&cart, &catalog), u64::MAX);
        assert_eq!(bulk.discount_cents(&cart, &catalog), u64::MAX);

        let mut calculator = PriceCalculator::new();
        calculator.add_discount(author);
        assert_eq!(calculator.total_cents(&cart, &catalog).unwrap(), 0);
    }

    #[test]
    fn calculator_without_discounts_returns_subtotal() {
        let cart = cart(&[(A, 2), (C, 1)]);
        let calculator = PriceCalculator::new();
        assert_eq!(calculator.total_cents(&cart, &catalog()).unwrap(), 3_498);
        assert_eq!(calculator.total_cents(&Cart::new(), &catalog()).unwrap(), 0);
    }

    #[test]
    fn calculator_takes_only_the_largest_discount() {
        // Subtotal: 999 + 2000 + 1500 = 4499.
        let cart = cart(&[(A, 1), (B, 1), (C, 1)]);
        let catalog = catalog();

        let mut calculator = PriceCalculator::new();
        // Ann 20%: 199 + 400 = 599.
        calculator.add_discount(AuthorDiscount::new("Ann", 20).unwrap());
        // Bulk 10%: 449.
        calculator.add_discount(BulkDiscount::new(3, 10).unwrap());
        // Bob 50%: 750. Largest.
        calculator.add_discount(AuthorDiscount::new("Bob", 50).unwrap());
        // Does not apply.
        calculator.add_discount(BulkDiscount::new(10, 90).unwrap());

        assert_eq!(
            calculator.total_cents(&cart, &catalog).unwrap(),
            4_499 - 750
        );
    }

    #[test]
    fn calculator_propagates_subtotal_errors() {
        let cart = cart(&[(A, 1), ("9780000000019", 1)]);
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(0, 10).unwrap());
        let err = calculator.total_cents(&cart, &catalog()).unwrap_err();
        assert_eq!(err.missing_isbns(), [isbn("9780000000019")]);
    }

    /// A user-defined discount: a fixed amount off each copy of one ISBN.
    #[derive(Debug)]
    struct FixedOffIsbn {
        isbn: Isbn,
        cents_per_copy: u64,
    }

    impl Discount for FixedOffIsbn {
        fn discount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
            cart.lines()
                .find(|line| line.isbn() == &self.isbn)
                .map_or(0, |line| {
                    self.cents_per_copy
                        .saturating_mul(u64::from(line.quantity()))
                })
        }
    }

    #[test]
    fn calculator_accepts_user_defined_discounts() {
        // Subtotal: 2 x 1500 = 3000.
        let cart = cart(&[(C, 2)]);
        let catalog = catalog();

        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(1, 10).unwrap()); // 300
        calculator.add_discount(FixedOffIsbn {
            isbn: isbn(C),
            cents_per_copy: 400,
        }); // 800, largest
        assert_eq!(calculator.total_cents(&cart, &catalog).unwrap(), 2_200);
    }

    #[test]
    fn calculator_caps_discount_at_subtotal() {
        let cart = cart(&[(C, 1)]);
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(FixedOffIsbn {
            isbn: isbn(C),
            cents_per_copy: 1_000_000,
        });
        assert_eq!(calculator.total_cents(&cart, &catalog()).unwrap(), 0);
    }

    #[test]
    fn types_are_send_and_sync() {
        const fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<AuthorDiscount>();
        assert_send_sync::<BulkDiscount>();
        assert_send_sync::<PriceCalculator>();
        assert_send_sync::<InvalidPercentError>();
    }
}
