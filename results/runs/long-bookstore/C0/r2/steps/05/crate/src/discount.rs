//! Discounts and price calculation.
//!
//! Implement [`Discount`] to define your own kind of discount, then register
//! it with [`PriceCalculator::add_discount`] alongside the built-in ones.

use std::fmt;

use crate::cart::{Cart, CartError};
use crate::catalog::Catalog;

/// A rule that takes some amount off a cart's price.
///
/// Implementations should return the number of cents to take off, or 0 if the
/// discount does not apply. [`PriceCalculator`] only calls this after checking
/// that every ISBN in the cart is in the catalog and the subtotal fits in a
/// `u64`, so implementations may treat lookups of cart ISBNs as infallible
/// there. Returning more than the subtotal is allowed; the total is then 0.
pub trait Discount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// Errors from constructing a built-in discount.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DiscountError {
    /// The percentage was greater than 100.
    InvalidPercent(u8),
}

impl fmt::Display for DiscountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiscountError::InvalidPercent(p) => {
                write!(f, "discount percentage must be at most 100, got {p}")
            }
        }
    }
}

impl std::error::Error for DiscountError {}

fn check_percent(percent: u8) -> Result<u8, DiscountError> {
    if percent > 100 {
        Err(DiscountError::InvalidPercent(percent))
    } else {
        Ok(percent)
    }
}

/// `percent`% of `amount`, rounded down. Never exceeds `amount` for percent <= 100.
fn percent_of(amount: u64, percent: u8) -> u64 {
    (u128::from(amount) * u128::from(percent) / 100) as u64
}

/// Takes a percentage off every copy of every book by one author.
///
/// The author must match [`Book::author`](crate::Book::author) exactly
/// (case-sensitive). The discount is computed per copy and rounded down to
/// whole cents per copy, then multiplied by the quantity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// Fails if `percent` is greater than 100.
    pub fn new(author: impl Into<String>, percent: u8) -> Result<Self, DiscountError> {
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
                    percent_of(book.price_cents(), self.percent)
                        .saturating_mul(u64::from(line.quantity()))
                })
            })
            .fold(0u64, u64::saturating_add)
    }
}

/// Takes a percentage off the whole subtotal when the cart holds at least
/// `min_items` copies in total. Rounded down to whole cents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Fails if `percent` is greater than 100.
    pub fn new(min_items: u32, percent: u8) -> Result<Self, DiscountError> {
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
        // If the subtotal can't be computed, the discount doesn't apply;
        // PriceCalculator reports that error itself before asking discounts.
        cart.subtotal_cents(catalog)
            .map_or(0, |subtotal| percent_of(subtotal, self.percent))
    }
}

/// Computes a cart's total: its subtotal minus the single largest discount.
///
/// Discounts do not stack. Discounts must be `Send + Sync` so a calculator can
/// be shared between threads.
#[derive(Default)]
pub struct PriceCalculator {
    discounts: Vec<Box<dyn Discount + Send + Sync>>,
}

impl PriceCalculator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a discount, built-in or user-defined.
    pub fn add_discount<D: Discount + Send + Sync + 'static>(&mut self, discount: D) {
        self.discounts.push(Box::new(discount));
    }

    /// The cart's subtotal minus the largest amount any registered discount
    /// offers, never going below 0.
    ///
    /// Fails with the same errors as [`Cart::subtotal_cents`].
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, CartError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        let best = self
            .discounts
            .iter()
            .map(|d| d.amount_cents(cart, catalog))
            .max()
            .unwrap_or(0);
        Ok(subtotal.saturating_sub(best))
    }
}

impl fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PriceCalculator")
            .field("discounts", &self.discounts.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isbn::Isbn;

    const A: &str = "9780306406157"; // Ann, 1000
    const B: &str = "9781861972712"; // Bob, 333
    const C: &str = "9783161484100"; // Ann, 999
    const UNKNOWN: &str = "9780000000002";

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    fn catalog() -> Catalog {
        let mut c = Catalog::new();
        c.add(isbn(A), "Book A", "Ann", 1000).unwrap();
        c.add(isbn(B), "Book B", "Bob", 333).unwrap();
        c.add(isbn(C), "Book C", "Ann", 999).unwrap();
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
        assert_eq!(
            AuthorDiscount::new("Ann", 101),
            Err(DiscountError::InvalidPercent(101))
        );
        assert_eq!(
            BulkDiscount::new(1, 255),
            Err(DiscountError::InvalidPercent(255))
        );
        assert!(AuthorDiscount::new("Ann", 100).is_ok());
        assert!(BulkDiscount::new(1, 0).is_ok());
    }

    #[test]
    fn author_discount_applies_per_copy_rounded_down() {
        let d = AuthorDiscount::new("Ann", 15).unwrap();
        let cat = catalog();
        // A: 15% of 1000 = 150, x2 = 300. C: 15% of 999 = 149.85 -> 149, x3 = 447.
        // B is by Bob: nothing.
        let c = cart(&[(A, 2), (B, 5), (C, 3)]);
        assert_eq!(d.amount_cents(&c, &cat), 300 + 447);
    }

    #[test]
    fn author_discount_is_exact_match() {
        let cat = catalog();
        let c = cart(&[(A, 1)]);
        assert_eq!(
            AuthorDiscount::new("ann", 50)
                .unwrap()
                .amount_cents(&c, &cat),
            0
        );
        assert_eq!(
            AuthorDiscount::new("Nobody", 50)
                .unwrap()
                .amount_cents(&c, &cat),
            0
        );
    }

    #[test]
    fn bulk_discount_threshold() {
        let d = BulkDiscount::new(5, 10).unwrap();
        let cat = catalog();
        // 4 copies: below threshold.
        assert_eq!(d.amount_cents(&cart(&[(A, 2), (B, 2)]), &cat), 0);
        // 5 copies: subtotal 2*1000 + 3*333 = 2999, 10% = 299.9 -> 299.
        assert_eq!(d.amount_cents(&cart(&[(A, 2), (B, 3)]), &cat), 299);
    }

    #[test]
    fn bulk_discount_ignores_uncomputable_subtotal() {
        let d = BulkDiscount::new(1, 10).unwrap();
        assert_eq!(d.amount_cents(&cart(&[(UNKNOWN, 3)]), &catalog()), 0);
    }

    #[test]
    fn calculator_without_discounts_returns_subtotal() {
        let calc = PriceCalculator::new();
        let c = cart(&[(A, 2), (B, 1)]);
        assert_eq!(calc.total_cents(&c, &catalog()), Ok(2333));
        assert_eq!(calc.total_cents(&Cart::new(), &catalog()), Ok(0));
    }

    #[test]
    fn calculator_uses_largest_discount_only() {
        let cat = catalog();
        let mut calc = PriceCalculator::new();
        calc.add_discount(AuthorDiscount::new("Ann", 20).unwrap());
        calc.add_discount(BulkDiscount::new(3, 10).unwrap());

        // Subtotal 2*1000 + 1*333 = 2333.
        // Author: 2*200 = 400. Bulk: 233. Best = 400, not 633.
        let c = cart(&[(A, 2), (B, 1)]);
        assert_eq!(calc.total_cents(&c, &cat), Ok(2333 - 400));

        // Subtotal 10*333 = 3330. Author: 0. Bulk: 333.
        let c = cart(&[(B, 10)]);
        assert_eq!(calc.total_cents(&c, &cat), Ok(3330 - 333));

        // 1 copy of B: neither applies.
        assert_eq!(calc.total_cents(&cart(&[(B, 1)]), &cat), Ok(333));
    }

    #[test]
    fn calculator_reports_unknown_isbn() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(BulkDiscount::new(1, 10).unwrap());
        assert_eq!(
            calc.total_cents(&cart(&[(A, 1), (UNKNOWN, 1)]), &catalog()),
            Err(CartError::UnknownIsbn(isbn(UNKNOWN)))
        );
    }

    /// A user-defined discount: a fixed amount off once the subtotal reaches a
    /// threshold.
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
        let cat = catalog();
        let mut calc = PriceCalculator::new();
        calc.add_discount(SpendAndSave {
            threshold_cents: 2000,
            off_cents: 500,
        });
        calc.add_discount(AuthorDiscount::new("Ann", 10).unwrap());

        // Subtotal 1000: below threshold; author discount 100 wins.
        assert_eq!(calc.total_cents(&cart(&[(A, 1)]), &cat), Ok(900));
        // Subtotal 2000: custom 500 beats author 200.
        assert_eq!(calc.total_cents(&cart(&[(A, 2)]), &cat), Ok(1500));
    }

    #[test]
    fn discount_larger_than_subtotal_gives_zero() {
        struct Everything;
        impl Discount for Everything {
            fn amount_cents(&self, _: &Cart, _: &Catalog) -> u64 {
                u64::MAX
            }
        }
        let mut calc = PriceCalculator::new();
        calc.add_discount(Everything);
        assert_eq!(calc.total_cents(&cart(&[(A, 3)]), &catalog()), Ok(0));
    }

    #[test]
    fn hundred_percent_and_large_prices_do_not_overflow() {
        let mut cat = Catalog::new();
        cat.add(isbn(A), "Pricey", "Ann", u64::MAX / 2).unwrap();
        let c = cart(&[(A, 2)]);
        let mut calc = PriceCalculator::new();
        calc.add_discount(BulkDiscount::new(1, 100).unwrap());
        assert_eq!(calc.total_cents(&c, &cat), Ok(0));
        assert_eq!(
            AuthorDiscount::new("Ann", 100)
                .unwrap()
                .amount_cents(&c, &cat),
            u64::MAX / 2 * 2
        );
    }
}
