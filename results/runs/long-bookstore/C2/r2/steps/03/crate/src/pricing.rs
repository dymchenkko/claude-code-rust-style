//! Pricing a cart with discounts.

use std::fmt;

use crate::{Cart, Catalog, Discount, SubtotalError};

/// Computes the price of a cart, applying the best of a set of discounts.
///
/// Discounts do not stack: only the single largest applicable discount is
/// taken off the subtotal.
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, BulkDiscount, Cart, Catalog, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Title", "Jane Doe", 1_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 10)?;
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(AuthorDiscount::new("Jane Doe", 10)?);
/// calculator.add_discount(BulkDiscount::new(10, 15)?);
///
/// // The 15% bulk discount beats the 10% author discount.
/// assert_eq!(calculator.total_cents(&cart, &catalog)?, 8_500);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Default)]
pub struct PriceCalculator {
    discounts: Vec<Box<dyn Discount + Send + Sync>>,
}

impl PriceCalculator {
    /// Creates a calculator with no discounts.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a discount, either built-in or user-defined.
    ///
    /// The discount must be `Send + Sync` so that the calculator can be shared
    /// across threads.
    pub fn add_discount(&mut self, discount: impl Discount + Send + Sync + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// Returns the cart's subtotal minus the single largest discount.
    ///
    /// Each registered discount is asked how much it takes off; the largest
    /// amount is subtracted from the subtotal. A discount larger than the
    /// subtotal is capped at the subtotal, so the total is never negative.
    /// With no discounts registered, this is the subtotal.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if [`Cart::subtotal_cents`] fails, i.e. if
    /// an ISBN in the cart is not in the catalog or the subtotal overflows.
    /// Discounts are not consulted in that case.
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        let best = self
            .discounts
            .iter()
            .map(|d| d.discount_cents(cart, catalog))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AuthorDiscount, BulkDiscount, Isbn};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";

    // A by Jane (1000), B by John (2000).
    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Jane", 1_000).unwrap();
        catalog.add(isbn(B), "B", "John", 2_000).unwrap();
        catalog
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, qty) in items {
            cart.add(isbn(text), qty).unwrap();
        }
        cart
    }

    /// A user-defined discount: a fixed number of cents off each copy of one
    /// ISBN ("buy this book, get N cents off each").
    struct PerCopyOff {
        isbn: Isbn,
        cents: u64,
    }

    impl Discount for PerCopyOff {
        fn discount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
            cart.lines()
                .find(|l| l.isbn() == &self.isbn)
                .map_or(0, |l| self.cents.saturating_mul(u64::from(l.quantity())))
        }
    }

    /// A user-defined discount that always returns a fixed amount.
    struct Fixed(u64);

    impl Discount for Fixed {
        fn discount_cents(&self, _cart: &Cart, _catalog: &Catalog) -> u64 {
            self.0
        }
    }

    #[test]
    fn no_discounts_gives_subtotal() {
        let calc = PriceCalculator::new();
        assert_eq!(
            calc.total_cents(&cart(&[(A, 2), (B, 1)]), &catalog())
                .unwrap(),
            4_000
        );
        assert_eq!(calc.total_cents(&Cart::new(), &catalog()).unwrap(), 0);
    }

    #[test]
    fn user_defined_discount_is_applied() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(PerCopyOff {
            isbn: isbn(B),
            cents: 300,
        });
        let cart = cart(&[(A, 1), (B, 2)]);
        // 1_000 + 4_000 - 2 * 300.
        assert_eq!(calc.total_cents(&cart, &catalog()).unwrap(), 4_400);
    }

    #[test]
    fn largest_discount_wins_and_discounts_do_not_stack() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(AuthorDiscount::new("Jane", 50).unwrap()); // 50% of 3_000 = 1_500
        calc.add_discount(BulkDiscount::new(4, 10).unwrap()); // 10% of 7_000 = 700
        calc.add_discount(PerCopyOff {
            isbn: isbn(B),
            cents: 100,
        }); // 200
        let cart = cart(&[(A, 3), (B, 2)]);
        assert_eq!(calc.total_cents(&cart, &catalog()).unwrap(), 7_000 - 1_500);
    }

    #[test]
    fn best_discount_depends_on_cart() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(AuthorDiscount::new("Jane", 50).unwrap());
        calc.add_discount(BulkDiscount::new(3, 20).unwrap());
        let catalog = catalog();

        // Only John's books, under the bulk threshold: nothing applies.
        assert_eq!(calc.total_cents(&cart(&[(B, 2)]), &catalog).unwrap(), 4_000);
        // Bulk applies: 20% of 6_000 = 1_200.
        assert_eq!(calc.total_cents(&cart(&[(B, 3)]), &catalog).unwrap(), 4_800);
        // Author wins: 50% of 3_000 = 1_500 vs 20% of 5_000 = 1_000.
        assert_eq!(
            calc.total_cents(&cart(&[(A, 3), (B, 1)]), &catalog)
                .unwrap(),
            3_500
        );
    }

    #[test]
    fn discount_is_capped_at_subtotal() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(Fixed(u64::MAX));
        assert_eq!(calc.total_cents(&cart(&[(A, 1)]), &catalog()).unwrap(), 0);
        assert_eq!(calc.total_cents(&Cart::new(), &catalog()).unwrap(), 0);
    }

    #[test]
    fn hundred_percent_discount_makes_it_free() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(BulkDiscount::new(1, 100).unwrap());
        assert_eq!(
            calc.total_cents(&cart(&[(A, 1), (B, 1)]), &catalog())
                .unwrap(),
            0
        );
    }

    #[test]
    fn subtotal_error_is_propagated_without_consulting_discounts() {
        struct Counting(Arc<AtomicUsize>);
        impl Discount for Counting {
            fn discount_cents(&self, _: &Cart, _: &Catalog) -> u64 {
                self.0.fetch_add(1, Ordering::Relaxed);
                0
            }
        }

        let calls = Arc::new(AtomicUsize::new(0));
        let mut calc = PriceCalculator::new();
        calc.add_discount(Counting(Arc::clone(&calls)));

        let err = calc
            .total_cents(&cart(&[(A, 1)]), &Catalog::new())
            .unwrap_err();
        assert_eq!(err.unknown_isbn(), Some(&isbn(A)));
        assert_eq!(calls.load(Ordering::Relaxed), 0);

        calc.total_cents(&cart(&[(A, 1)]), &catalog()).unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn debug_shows_discount_count() {
        let mut calc = PriceCalculator::new();
        calc.add_discount(Fixed(1));
        assert_eq!(format!("{calc:?}"), "PriceCalculator { discounts: 1 }");
    }

    #[test]
    fn calculator_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<PriceCalculator>();
    }
}
