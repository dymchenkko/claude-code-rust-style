//! Discounts and final pricing.
//!
//! Implement [`Discount`] to write a new kind of discount, then register it with
//! [`PriceCalculator::add_discount`]. Discounts do not stack: the calculator applies
//! only the single largest one.

use std::error::Error;
use std::fmt;

use crate::cart::{Cart, SubtotalError};
use crate::catalog::Catalog;

/// A rule that takes some amount off a cart's price.
///
/// [`PriceCalculator`] only asks a discount for its amount after the cart's
/// subtotal has been computed successfully, so implementations may assume every
/// ISBN in the cart is in the catalog and the subtotal fits in a `u64`.
///
/// Implementations do not need to cap the amount: the calculator never takes off
/// more than the subtotal.
pub trait Discount {
    /// How many cents this discount takes off `cart`. Return 0 if it does not apply.
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// A discount percentage was greater than 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPercent(pub u8);

impl fmt::Display for InvalidPercent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "discount percent must be at most 100, got {}", self.0)
    }
}

impl Error for InvalidPercent {}

fn check_percent(percent: u8) -> Result<u8, InvalidPercent> {
    if percent > 100 {
        Err(InvalidPercent(percent))
    } else {
        Ok(percent)
    }
}

/// `percent`% of `cents`, rounded down. Never overflows, and is at most `cents`
/// because `percent <= 100`.
fn percent_of(cents: u64, percent: u8) -> u64 {
    (u128::from(cents) * u128::from(percent) / 100) as u64
}

/// Takes `percent`% off every copy of every book by one author.
///
/// The author must match exactly (case-sensitive), as in [`Catalog::books_by`].
/// Rounding is per copy: each copy's saving is rounded down to whole cents, then
/// multiplied by the quantity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// Fails if `percent` is greater than 100.
    pub fn new(author: impl Into<String>, percent: u8) -> Result<Self, InvalidPercent> {
        Ok(AuthorDiscount {
            author: author.into(),
            percent: check_percent(percent)?,
        })
    }

    pub fn author(&self) -> &str {
        &self.author
    }

    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for AuthorDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        cart.lines()
            .iter()
            .filter_map(|line| {
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author).then(|| {
                    percent_of(book.price_cents(), self.percent) * u64::from(line.quantity())
                })
            })
            // Each term is at most that line's cost, so the sum is at most the
            // subtotal; saturate anyway in case the subtotal itself overflowed.
            .fold(0u64, u64::saturating_add)
    }
}

/// Takes `percent`% off the whole subtotal when the cart holds at least
/// `min_items` copies in total.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Fails if `percent` is greater than 100.
    pub fn new(min_items: u32, percent: u8) -> Result<Self, InvalidPercent> {
        Ok(BulkDiscount {
            min_items,
            percent: check_percent(percent)?,
        })
    }

    pub fn min_items(&self) -> u32 {
        self.min_items
    }

    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for BulkDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        cart.subtotal_cents(catalog)
            .map_or(0, |subtotal| percent_of(subtotal, self.percent))
    }
}

/// Works out what a cart costs after discounts.
///
/// Holds any number of discounts and applies the single largest one.
/// Discounts must be `Send + Sync` so a calculator can be shared between threads.
#[derive(Default)]
pub struct PriceCalculator {
    discounts: Vec<Box<dyn Discount + Send + Sync>>,
}

impl fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PriceCalculator")
            .field("discounts", &self.discounts.len())
            .finish()
    }
}

impl PriceCalculator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a discount, built-in or user-defined.
    pub fn add_discount<D>(&mut self, discount: D)
    where
        D: Discount + Send + Sync + 'static,
    {
        self.discounts.push(Box::new(discount));
    }

    /// The largest discount that applies to `cart`, capped at the subtotal.
    /// Zero if there are no discounts or none apply.
    pub fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(self.best_discount(cart, catalog, subtotal))
    }

    /// The subtotal minus the single largest applicable discount. Never negative.
    ///
    /// Fails for the same reasons as [`Cart::subtotal_cents`].
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(subtotal - self.best_discount(cart, catalog, subtotal))
    }

    fn best_discount(&self, cart: &Cart, catalog: &Catalog, subtotal: u64) -> u64 {
        self.discounts
            .iter()
            .map(|d| d.amount_cents(cart, catalog))
            .max()
            .unwrap_or(0)
            .min(subtotal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isbn::Isbn;

    const ANN_1: &str = "9780306406157";
    const ANN_2: &str = "9780262033848";
    const BOB_1: &str = "9783161484100";
    const UNKNOWN: &str = "9791090636071";

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    fn catalog() -> Catalog {
        let mut c = Catalog::new();
        c.add(isbn(ANN_1), "Ann One", "Ann", 999).unwrap();
        c.add(isbn(ANN_2), "Ann Two", "Ann", 2000).unwrap();
        c.add(isbn(BOB_1), "Bob One", "Bob", 1500).unwrap();
        c
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(s, q) in items {
            cart.add(isbn(s), q).unwrap();
        }
        cart
    }

    #[test]
    fn percent_over_100_rejected() {
        assert_eq!(AuthorDiscount::new("Ann", 101), Err(InvalidPercent(101)));
        assert_eq!(BulkDiscount::new(1, 255), Err(InvalidPercent(255)));
        assert!(AuthorDiscount::new("Ann", 100).is_ok());
        assert!(BulkDiscount::new(1, 0).is_ok());
        assert_eq!(
            InvalidPercent(101).to_string(),
            "discount percent must be at most 100, got 101"
        );
    }

    #[test]
    fn author_discount_applies_per_copy_rounded_down() {
        let d = AuthorDiscount::new("Ann", 10).unwrap();
        // 10% of 999 = 99.9 -> 99 per copy, x3 = 297 (not floor(299.7) = 299).
        // 10% of 2000 = 200. Bob's book is not discounted.
        let c = cart(&[(ANN_1, 3), (ANN_2, 1), (BOB_1, 2)]);
        assert_eq!(d.amount_cents(&c, &catalog()), 297 + 200);
    }

    #[test]
    fn author_discount_is_zero_without_matching_books() {
        let d = AuthorDiscount::new("ann", 50).unwrap(); // case-sensitive
        let c = cart(&[(ANN_1, 1), (BOB_1, 1)]);
        assert_eq!(d.amount_cents(&c, &catalog()), 0);
        assert_eq!(d.amount_cents(&Cart::new(), &catalog()), 0);
    }

    #[test]
    fn bulk_discount_threshold() {
        let d = BulkDiscount::new(3, 15).unwrap();
        let cat = catalog();
        // 2 copies: below threshold.
        assert_eq!(d.amount_cents(&cart(&[(ANN_1, 1), (BOB_1, 1)]), &cat), 0);
        // Exactly 3 copies: subtotal 999 + 1500*2 = 3999, 15% = 599.85 -> 599.
        assert_eq!(d.amount_cents(&cart(&[(ANN_1, 1), (BOB_1, 2)]), &cat), 599);
    }

    #[test]
    fn no_discounts_means_total_is_subtotal() {
        let calc = PriceCalculator::new();
        let c = cart(&[(ANN_1, 2), (BOB_1, 1)]);
        assert_eq!(calc.total_cents(&c, &catalog()), Ok(999 * 2 + 1500));
        assert_eq!(calc.discount_cents(&c, &catalog()), Ok(0));
        assert_eq!(calc.total_cents(&Cart::new(), &catalog()), Ok(0));
    }

    #[test]
    fn largest_discount_wins_and_discounts_do_not_stack() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(AuthorDiscount::new("Ann", 50).unwrap());
        calc.add_discount(BulkDiscount::new(2, 10).unwrap());
        let cat = catalog();

        // Subtotal 2000 + 1500 = 3500. Author: 1000. Bulk: 350. Author wins.
        let c = cart(&[(ANN_2, 1), (BOB_1, 1)]);
        assert_eq!(calc.discount_cents(&c, &cat), Ok(1000));
        assert_eq!(calc.total_cents(&c, &cat), Ok(2500));

        // Subtotal 1500 * 4 = 6000. Author: 0. Bulk: 600. Bulk wins.
        let c = cart(&[(BOB_1, 4)]);
        assert_eq!(calc.total_cents(&c, &cat), Ok(5400));

        // Single Bob copy: neither applies.
        let c = cart(&[(BOB_1, 1)]);
        assert_eq!(calc.total_cents(&c, &cat), Ok(1500));
    }

    #[test]
    fn order_of_registration_does_not_matter() {
        let c = cart(&[(ANN_2, 1), (BOB_1, 1)]);
        let mut a = PriceCalculator::new();
        a.add_discount(AuthorDiscount::new("Ann", 50).unwrap());
        a.add_discount(BulkDiscount::new(2, 10).unwrap());
        let mut b = PriceCalculator::new();
        b.add_discount(BulkDiscount::new(2, 10).unwrap());
        b.add_discount(AuthorDiscount::new("Ann", 50).unwrap());
        assert_eq!(a.total_cents(&c, &catalog()), b.total_cents(&c, &catalog()));
    }

    #[test]
    fn hundred_percent_makes_it_free() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(BulkDiscount::new(0, 100).unwrap());
        assert_eq!(calc.total_cents(&cart(&[(ANN_1, 3)]), &catalog()), Ok(0));
    }

    #[test]
    fn unknown_isbn_is_reported_even_with_discounts() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(BulkDiscount::new(0, 10).unwrap());
        let c = cart(&[(ANN_1, 1), (UNKNOWN, 1)]);
        assert_eq!(
            calc.total_cents(&c, &catalog()),
            Err(SubtotalError::UnknownIsbn(isbn(UNKNOWN)))
        );
        assert_eq!(
            calc.discount_cents(&c, &catalog()),
            Err(SubtotalError::UnknownIsbn(isbn(UNKNOWN)))
        );
    }

    #[test]
    fn large_prices_do_not_overflow() {
        let mut cat = Catalog::new();
        cat.add(isbn(ANN_1), "Huge", "Ann", u64::MAX).unwrap();
        let c = cart(&[(ANN_1, 1)]);
        let author = AuthorDiscount::new("Ann", 50).unwrap();
        let bulk = BulkDiscount::new(1, 50).unwrap();
        assert_eq!(author.amount_cents(&c, &cat), u64::MAX / 2);
        assert_eq!(bulk.amount_cents(&c, &cat), u64::MAX / 2);
    }

    /// A user-written discount: a fixed amount off once the subtotal reaches a threshold.
    struct SpendAndSave {
        threshold_cents: u64,
        off_cents: u64,
    }

    impl Discount for SpendAndSave {
        fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
            match cart.subtotal_cents(catalog) {
                Ok(s) if s >= self.threshold_cents => self.off_cents,
                _ => 0,
            }
        }
    }

    #[test]
    fn user_defined_discount() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(SpendAndSave {
            threshold_cents: 3000,
            off_cents: 700,
        });
        calc.add_discount(BulkDiscount::new(2, 10).unwrap());
        let cat = catalog();

        // Subtotal 3500: SpendAndSave 700 beats Bulk 350.
        let c = cart(&[(ANN_2, 1), (BOB_1, 1)]);
        assert_eq!(calc.total_cents(&c, &cat), Ok(2800));

        // Subtotal 1998: below threshold, Bulk gives 199.
        let c = cart(&[(ANN_1, 2)]);
        assert_eq!(calc.total_cents(&c, &cat), Ok(1998 - 199));
    }

    #[test]
    fn discount_larger_than_subtotal_is_capped() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(SpendAndSave {
            threshold_cents: 0,
            off_cents: 1_000_000,
        });
        let c = cart(&[(ANN_1, 1)]);
        assert_eq!(calc.discount_cents(&c, &catalog()), Ok(999));
        assert_eq!(calc.total_cents(&c, &catalog()), Ok(0));
    }

    #[test]
    fn calculator_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<PriceCalculator>();
    }
}
