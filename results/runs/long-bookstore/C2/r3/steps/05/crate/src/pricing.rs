//! Pricing a cart with discounts.

use std::fmt;
use std::sync::Arc;

use crate::{Cart, Catalog, Discount, PricingContext, SubtotalError};

/// Prices a [`Cart`], applying the best of a set of [`Discount`]s.
///
/// Discounts don't stack: [`total_cents`](Self::total_cents) takes off only
/// the single largest discount that applies.
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, BulkDiscount, Cart, Catalog, Isbn, PriceCalculator};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "Ada", 1_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 4)?;
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(AuthorDiscount::new("Ada", 10)?); // 400 off
/// calculator.add_discount(BulkDiscount::new(3, 20)?); // 800 off
///
/// assert_eq!(calculator.total_cents(&cart, &catalog)?, 4_000 - 800);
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
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a discount to be considered when pricing carts.
    ///
    /// Accepts any [`Discount`]: the built-in ones or your own.
    pub fn add_discount(&mut self, discount: impl Discount + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// Returns the number of discounts added.
    #[must_use]
    pub fn discount_count(&self) -> usize {
        self.discounts.len()
    }

    /// Returns the largest discount that applies to `cart`, in cents.
    ///
    /// The result is never more than the cart's subtotal, and is 0 if no
    /// discount applies.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if the cart's subtotal cannot be computed;
    /// see [`Cart::subtotal_cents`].
    pub fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let context = PricingContext::new(cart, catalog)?;
        Ok(self.best_discount(&context))
    }

    /// Returns the cart's subtotal minus the largest discount that applies,
    /// in cents.
    ///
    /// The total is never negative: a discount larger than the subtotal makes
    /// the total 0.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if the cart's subtotal cannot be computed;
    /// see [`Cart::subtotal_cents`].
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let context = PricingContext::new(cart, catalog)?;
        Ok(context.subtotal_cents() - self.best_discount(&context))
    }

    fn best_discount(&self, context: &PricingContext<'_>) -> u64 {
        self.discounts
            .iter()
            .map(|discount| discount.discount_cents(context))
            .max()
            .unwrap_or(0)
            .min(context.subtotal_cents())
    }
}

impl fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PriceCalculator")
            .field("discount_count", &self.discounts.len())
            .finish_non_exhaustive()
    }
}

impl<D: Discount + ?Sized> Discount for Box<D> {
    fn discount_cents(&self, context: &PricingContext<'_>) -> u64 {
        (**self).discount_cents(context)
    }
}

impl<D: Discount + ?Sized> Discount for Arc<D> {
    fn discount_cents(&self, context: &PricingContext<'_>) -> u64 {
        (**self).discount_cents(context)
    }
}

impl<D: Discount + ?Sized> Discount for &D {
    fn discount_cents(&self, context: &PricingContext<'_>) -> u64 {
        (**self).discount_cents(context)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AuthorDiscount, BulkDiscount, Isbn};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9781861972712";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Signals", "Ada", 1_000).unwrap();
        catalog.add(isbn(B), "Systems", "Grace", 2_000).unwrap();
        catalog.add(isbn(C), "Structures", "Ada", 3_000).unwrap();
        catalog
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in items {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    /// A user-defined discount: a fixed amount off any cart containing a
    /// particular ISBN.
    struct CouponDiscount {
        isbn: Isbn,
        cents: u64,
    }

    impl Discount for CouponDiscount {
        fn discount_cents(&self, context: &PricingContext<'_>) -> u64 {
            if context.cart().quantity(&self.isbn) > 0 {
                self.cents
            } else {
                0
            }
        }
    }

    #[test]
    fn no_discounts_gives_subtotal() {
        let calculator = PriceCalculator::new();
        let cart = cart(&[(A, 2), (B, 1)]);
        assert_eq!(calculator.total_cents(&cart, &catalog()).unwrap(), 4_000);
        assert_eq!(calculator.discount_cents(&cart, &catalog()).unwrap(), 0);
    }

    #[test]
    fn empty_cart_totals_zero() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(0, 50).unwrap());
        calculator.add_discount(CouponDiscount {
            isbn: isbn(A),
            cents: 100,
        });
        assert_eq!(calculator.total_cents(&Cart::new(), &catalog()).unwrap(), 0);
    }

    #[test]
    fn user_defined_discount_is_applied() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(CouponDiscount {
            isbn: isbn(B),
            cents: 750,
        });
        let catalog = catalog();

        assert_eq!(
            calculator
                .total_cents(&cart(&[(A, 1), (B, 1)]), &catalog)
                .unwrap(),
            2_250
        );
        // Doesn't apply without the coupon's book.
        assert_eq!(
            calculator.total_cents(&cart(&[(A, 1)]), &catalog).unwrap(),
            1_000
        );
    }

    #[test]
    fn largest_discount_wins_and_discounts_do_not_stack() {
        let catalog = catalog();
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(AuthorDiscount::new("Ada", 10).unwrap());
        calculator.add_discount(BulkDiscount::new(5, 5).unwrap());
        calculator.add_discount(CouponDiscount {
            isbn: isbn(B),
            cents: 250,
        });

        // Subtotal 1_000 + 2_000 + 3_000 = 6_000, 3 items.
        // Author: 100 + 300 = 400. Bulk: n/a. Coupon: 250. Best: 400.
        let small = cart(&[(A, 1), (B, 1), (C, 1)]);
        assert_eq!(calculator.discount_cents(&small, &catalog).unwrap(), 400);
        assert_eq!(calculator.total_cents(&small, &catalog).unwrap(), 5_600);

        // Subtotal 4 * 2_000 + 1_000 = 9_000, 5 items.
        // Author: 100. Bulk: 450. Coupon: 250. Best: 450.
        let bulk = cart(&[(B, 4), (A, 1)]);
        assert_eq!(calculator.total_cents(&bulk, &catalog).unwrap(), 8_550);
    }

    #[test]
    fn order_of_adding_discounts_does_not_matter() {
        let catalog = catalog();
        let cart = cart(&[(A, 3), (B, 3)]);
        let make = |reverse: bool| {
            let mut calculator = PriceCalculator::new();
            let mut discounts: Vec<Box<dyn Discount>> = vec![
                Box::new(AuthorDiscount::new("Ada", 30).unwrap()),
                Box::new(BulkDiscount::new(6, 10).unwrap()),
            ];
            if reverse {
                discounts.reverse();
            }
            for discount in discounts {
                calculator.add_discount(discount);
            }
            calculator.total_cents(&cart, &catalog).unwrap()
        };
        assert_eq!(make(false), make(true));
        assert_eq!(make(false), 9_000 - 900);
    }

    #[test]
    fn discount_larger_than_subtotal_gives_zero() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(CouponDiscount {
            isbn: isbn(A),
            cents: u64::MAX,
        });
        let cart = cart(&[(A, 2)]);
        assert_eq!(calculator.total_cents(&cart, &catalog()).unwrap(), 0);
        assert_eq!(calculator.discount_cents(&cart, &catalog()).unwrap(), 2_000);
    }

    #[test]
    fn subtotal_errors_are_propagated() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(0, 10).unwrap());
        let cart = cart(&[(A, 1), ("9790000000001", 1)]);
        let err = calculator.total_cents(&cart, &catalog()).unwrap_err();
        assert_eq!(err.missing_isbns(), [isbn("9790000000001")]);
        assert!(calculator.discount_cents(&cart, &catalog()).is_err());
    }

    #[test]
    fn shared_and_boxed_discounts_are_accepted() {
        struct Counting(AtomicUsize);
        impl Discount for Counting {
            fn discount_cents(&self, _: &PricingContext<'_>) -> u64 {
                self.0.fetch_add(1, Ordering::Relaxed);
                0
            }
        }

        let shared = Arc::new(Counting(AtomicUsize::new(0)));
        let boxed: Box<dyn Discount> = Box::new(BulkDiscount::new(1, 50).unwrap());

        let mut calculator = PriceCalculator::new();
        calculator.add_discount(Arc::clone(&shared));
        calculator.add_discount(boxed);
        assert_eq!(calculator.discount_count(), 2);

        assert_eq!(
            calculator
                .total_cents(&cart(&[(A, 1)]), &catalog())
                .unwrap(),
            500
        );
        assert_eq!(shared.0.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn calculator_is_send_sync_and_debug() {
        fn assert_traits<T: Send + Sync + fmt::Debug>() {}
        assert_traits::<PriceCalculator>();

        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(1, 1).unwrap());
        assert_eq!(
            format!("{calculator:?}"),
            "PriceCalculator { discount_count: 1, .. }"
        );
    }
}
