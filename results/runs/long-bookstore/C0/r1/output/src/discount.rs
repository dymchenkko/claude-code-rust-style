//! Discounts and the final price of a cart.
//!
//! Implement [`Discount`] to write your own kind of discount, then register
//! it with [`PriceCalculator::add_discount`].

use crate::cart::{Cart, SubtotalError};
use crate::catalog::Catalog;

/// A rule that takes some amount off the price of a cart.
///
/// Implementations return how many cents they take off; 0 means the discount
/// does not apply. [`PriceCalculator::total_cents`] checks that every ISBN in
/// the cart is in the catalog (and that the subtotal fits in a `u64`) before
/// asking any discount, so implementations may treat a missing book as
/// contributing nothing. A discount larger than the subtotal is capped at the
/// subtotal; the total never goes below 0.
///
/// Discounts must be `Send + Sync` so a [`PriceCalculator`] can be shared
/// between threads.
///
/// Any `Fn(&Cart, &Catalog) -> u64` closure is also a discount.
pub trait Discount: Send + Sync {
    /// The number of cents this discount takes off `cart`.
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

impl<F> Discount for F
where
    F: Fn(&Cart, &Catalog) -> u64 + Send + Sync,
{
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        self(cart, catalog)
    }
}

/// `percent`% of `cents`, rounded down. Never exceeds `cents` when
/// `percent <= 100`.
fn percent_of(cents: u64, percent: u8) -> u64 {
    // u128 so the multiplication cannot overflow; the result is <= cents.
    (u128::from(cents) * u128::from(percent) / 100) as u64
}

fn check_percent(percent: u8) {
    assert!(
        percent <= 100,
        "discount percent must be 0..=100, got {percent}"
    );
}

/// Takes `percent`% off every copy of a book by one author.
///
/// The discount is computed per copy and rounded down to whole cents, then
/// multiplied by the number of copies. The author must match
/// [`Book::author`](crate::Book::author) exactly (case-sensitive).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// # Panics
    ///
    /// Panics if `percent` is greater than 100.
    pub fn new(author: impl Into<String>, percent: u8) -> AuthorDiscount {
        check_percent(percent);
        AuthorDiscount {
            author: author.into(),
            percent,
        }
    }

    pub fn author(&self) -> &str {
        &self.author
    }

    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for AuthorDiscount {
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        let total: u128 = cart
            .lines()
            .filter_map(|line| {
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author).then(|| {
                    u128::from(percent_of(book.price_cents(), self.percent))
                        * u128::from(line.quantity())
                })
            })
            .sum();
        // Each copy's discount is at most its price, so this is at most the
        // subtotal; saturate in case the caller skipped the subtotal check.
        u64::try_from(total).unwrap_or(u64::MAX)
    }
}

/// Takes `percent`% off the whole subtotal (rounded down to whole cents) when
/// the cart holds at least `min_items` copies in total.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// # Panics
    ///
    /// Panics if `percent` is greater than 100.
    pub fn new(min_items: u32, percent: u8) -> BulkDiscount {
        check_percent(percent);
        BulkDiscount { min_items, percent }
    }

    pub fn min_items(&self) -> u32 {
        self.min_items
    }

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
            Ok(subtotal) => percent_of(subtotal, self.percent),
            Err(_) => 0,
        }
    }
}

/// Works out what a cart costs after discounts.
///
/// Discounts don't stack: only the single largest applicable one is taken
/// off.
#[derive(Default)]
pub struct PriceCalculator {
    discounts: Vec<Box<dyn Discount>>,
}

impl PriceCalculator {
    pub fn new() -> PriceCalculator {
        PriceCalculator::default()
    }

    /// Registers a discount: a built-in one, a user-written type
    /// implementing [`Discount`], or a closure.
    pub fn add_discount(&mut self, discount: impl Discount + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// The largest discount any registered discount gives `cart`, capped at
    /// the subtotal. 0 if there are none or none apply.
    ///
    /// Fails the same way as [`Cart::subtotal_cents`].
    pub fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(self.best_discount(cart, catalog).min(subtotal))
    }

    /// The subtotal minus the single largest applicable discount.
    ///
    /// Fails the same way as [`Cart::subtotal_cents`]: if the cart holds an
    /// ISBN that isn't in the catalog, or the subtotal overflows.
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(subtotal.saturating_sub(self.best_discount(cart, catalog)))
    }

    fn best_discount(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        self.discounts
            .iter()
            .map(|d| d.discount_cents(cart, catalog))
            .max()
            .unwrap_or(0)
    }
}

impl std::fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PriceCalculator")
            .field("discounts", &self.discounts.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isbn::Isbn;

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    const DUNE: &str = "9780306406157";
    const CHILDREN: &str = "9781861972712";
    const EMMA: &str = "9780000000002";
    const MISSING: &str = "0000000000000";

    fn catalog() -> Catalog {
        let mut c = Catalog::new();
        c.add(isbn(DUNE), "Dune", "Frank Herbert", 1299).unwrap();
        c.add(isbn(CHILDREN), "Children of Dune", "Frank Herbert", 999)
            .unwrap();
        c.add(isbn(EMMA), "Emma", "Jane Austen", 500).unwrap();
        c
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(s, q) in items {
            cart.add(isbn(s), q);
        }
        cart
    }

    /// A user-written discount: a flat amount off if a given book is in the
    /// cart.
    struct BookCoupon {
        isbn: Isbn,
        cents: u64,
    }

    impl Discount for BookCoupon {
        fn discount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
            if cart.lines().any(|l| l.isbn() == &self.isbn) {
                self.cents
            } else {
                0
            }
        }
    }

    #[test]
    fn no_discounts_total_is_subtotal() {
        let calc = PriceCalculator::new();
        let cart = cart(&[(DUNE, 2), (EMMA, 1)]);
        assert_eq!(calc.total_cents(&cart, &catalog()), Ok(2 * 1299 + 500));
        assert_eq!(calc.discount_cents(&cart, &catalog()), Ok(0));
        assert_eq!(calc.total_cents(&Cart::new(), &catalog()), Ok(0));
    }

    #[test]
    fn author_discount_rounds_down_per_copy() {
        let d = AuthorDiscount::new("Frank Herbert", 10);
        // 10% of 1299 = 129.9 -> 129 per copy; 10% of 999 = 99.9 -> 99.
        // Emma is by someone else.
        let cart = cart(&[(DUNE, 3), (CHILDREN, 1), (EMMA, 4)]);
        assert_eq!(d.discount_cents(&cart, &catalog()), 3 * 129 + 99);
    }

    #[test]
    fn author_discount_does_not_apply_to_other_authors() {
        let d = AuthorDiscount::new("Frank Herbert", 50);
        assert_eq!(d.discount_cents(&cart(&[(EMMA, 2)]), &catalog()), 0);
        let case = AuthorDiscount::new("frank herbert", 50);
        assert_eq!(case.discount_cents(&cart(&[(DUNE, 1)]), &catalog()), 0);
    }

    #[test]
    fn author_discount_ignores_books_missing_from_catalog() {
        let d = AuthorDiscount::new("Frank Herbert", 10);
        let cart = cart(&[(MISSING, 1), (DUNE, 1)]);
        assert_eq!(d.discount_cents(&cart, &catalog()), 129);
    }

    #[test]
    fn bulk_discount_needs_min_items() {
        let d = BulkDiscount::new(5, 10);
        let catalog = catalog();
        assert_eq!(
            d.discount_cents(&cart(&[(DUNE, 2), (EMMA, 2)]), &catalog),
            0
        );
        // Exactly at the threshold; subtotal 2*1299 + 3*500 = 4098 -> 409.8.
        assert_eq!(
            d.discount_cents(&cart(&[(DUNE, 2), (EMMA, 3)]), &catalog),
            409
        );
    }

    #[test]
    fn bulk_discount_with_zero_min_always_applies() {
        let d = BulkDiscount::new(0, 20);
        assert_eq!(d.discount_cents(&cart(&[(EMMA, 1)]), &catalog()), 100);
        assert_eq!(d.discount_cents(&Cart::new(), &catalog()), 0);
    }

    #[test]
    fn largest_discount_wins_and_they_do_not_stack() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(AuthorDiscount::new("Frank Herbert", 10));
        calc.add_discount(BulkDiscount::new(3, 5));
        let catalog = catalog();

        // Subtotal 3*1299 = 3897. Author: 3*129 = 387. Bulk: 194.
        let c = cart(&[(DUNE, 3)]);
        assert_eq!(calc.discount_cents(&c, &catalog), Ok(387));
        assert_eq!(calc.total_cents(&c, &catalog), Ok(3897 - 387));

        // Subtotal 1299 + 10*500 = 6299. Author: 129. Bulk: 314.
        let c = cart(&[(DUNE, 1), (EMMA, 10)]);
        assert_eq!(calc.total_cents(&c, &catalog), Ok(6299 - 314));
    }

    #[test]
    fn user_defined_discount_type() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(BulkDiscount::new(1, 10));
        calc.add_discount(BookCoupon {
            isbn: isbn(EMMA),
            cents: 300,
        });
        let catalog = catalog();

        // Subtotal 1299 + 500 = 1799. Bulk: 179. Coupon: 300.
        let c = cart(&[(DUNE, 1), (EMMA, 1)]);
        assert_eq!(calc.total_cents(&c, &catalog), Ok(1799 - 300));

        // No Emma: coupon doesn't apply, bulk does.
        let c = cart(&[(DUNE, 1)]);
        assert_eq!(calc.total_cents(&c, &catalog), Ok(1299 - 129));
    }

    #[test]
    fn closure_discount() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(|cart: &Cart, _: &Catalog| u64::from(cart.item_count()) * 50);
        let c = cart(&[(EMMA, 3)]);
        assert_eq!(calc.total_cents(&c, &catalog()), Ok(1500 - 150));
    }

    #[test]
    fn discount_larger_than_subtotal_gives_zero() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(BookCoupon {
            isbn: isbn(EMMA),
            cents: 10_000,
        });
        let c = cart(&[(EMMA, 1)]);
        assert_eq!(calc.discount_cents(&c, &catalog()), Ok(500));
        assert_eq!(calc.total_cents(&c, &catalog()), Ok(0));
    }

    #[test]
    fn hundred_percent_is_free() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(AuthorDiscount::new("Jane Austen", 100));
        let c = cart(&[(EMMA, 2), (DUNE, 1)]);
        assert_eq!(calc.total_cents(&c, &catalog()), Ok(1299));
    }

    #[test]
    fn total_reports_unknown_isbn() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(BulkDiscount::new(0, 10));
        let c = cart(&[(DUNE, 1), (MISSING, 1)]);
        assert_eq!(
            calc.total_cents(&c, &catalog()),
            Err(SubtotalError::UnknownIsbn(isbn(MISSING)))
        );
    }

    #[test]
    fn huge_prices_do_not_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(DUNE), "Pricey", "X", u64::MAX).unwrap();
        let c = cart(&[(DUNE, 1)]);
        assert_eq!(
            AuthorDiscount::new("X", 50).discount_cents(&c, &catalog),
            u64::MAX / 2
        );
        assert_eq!(
            BulkDiscount::new(1, 100).discount_cents(&c, &catalog),
            u64::MAX
        );
    }

    #[test]
    #[should_panic(expected = "discount percent must be 0..=100")]
    fn author_percent_over_100_panics() {
        AuthorDiscount::new("X", 101);
    }

    #[test]
    #[should_panic(expected = "discount percent must be 0..=100")]
    fn bulk_percent_over_100_panics() {
        BulkDiscount::new(1, 101);
    }

    #[test]
    fn calculator_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<PriceCalculator>();
    }
}
