//! Computing a cart's total after discounts.

use std::fmt;

use crate::{Cart, Catalog, Discount, SubtotalError};

/// Computes cart totals, applying the best of a set of discounts.
///
/// Discounts do not stack: only the single largest applicable discount is
/// taken off.
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, BulkDiscount, Cart, Catalog, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "A Title", "An Author", 1000).unwrap();
///
/// let mut cart = Cart::new();
/// cart.add(isbn, 3).unwrap();
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(AuthorDiscount::new("An Author", 10));
/// calculator.add_discount(BulkDiscount::new(3, 20));
/// // Subtotal 3000; the bulk discount (600) beats the author discount (300).
/// assert_eq!(calculator.total_cents(&cart, &catalog), Ok(2400));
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

    /// Adds a discount to be considered by [`total_cents`](Self::total_cents).
    pub fn add_discount(&mut self, discount: impl Discount + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// Returns the cart's subtotal minus the largest applicable discount.
    ///
    /// Each discount's amount is capped at the subtotal, so the total is never
    /// negative. With no discounts this equals
    /// [`Cart::subtotal_cents`].
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Cart::subtotal_cents`]. Discounts are not
    /// consulted if the subtotal fails.
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        let best = self
            .discounts
            .iter()
            .map(|discount| discount.discount_cents(cart, catalog))
            .max()
            .unwrap_or(0)
            .min(subtotal);
        Ok(subtotal - best)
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

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9783161484100";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    /// A (1000 cents) by Alice, B (500 cents) by Bob.
    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Alice", 1000).unwrap();
        catalog.add(isbn(ISBN_B), "B", "Bob", 500).unwrap();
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
    /// given ISBN.
    struct CouponDiscount {
        isbn: Isbn,
        cents: u64,
    }

    impl Discount for CouponDiscount {
        fn discount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
            if cart.lines().iter().any(|line| line.isbn() == &self.isbn) {
                self.cents
            } else {
                0
            }
        }
    }

    #[test]
    fn no_discounts_gives_subtotal() {
        let cart = cart(&[(ISBN_A, 2), (ISBN_B, 1)]);
        assert_eq!(
            PriceCalculator::new().total_cents(&cart, &catalog()),
            Ok(2500)
        );
    }

    #[test]
    fn empty_cart_totals_zero() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(0, 50));
        assert_eq!(calculator.total_cents(&Cart::new(), &catalog()), Ok(0));
    }

    #[test]
    fn applies_only_the_largest_discount() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(AuthorDiscount::new("Alice", 10)); // 200
        calculator.add_discount(BulkDiscount::new(3, 20)); // 500
        calculator.add_discount(AuthorDiscount::new("Bob", 50)); // 250

        let cart = cart(&[(ISBN_A, 2), (ISBN_B, 1)]);
        assert_eq!(calculator.total_cents(&cart, &catalog()), Ok(2000));
    }

    #[test]
    fn inapplicable_discounts_are_ignored() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(10, 50));
        calculator.add_discount(AuthorDiscount::new("Carol", 50));
        let cart = cart(&[(ISBN_A, 1)]);
        assert_eq!(calculator.total_cents(&cart, &catalog()), Ok(1000));
    }

    #[test]
    fn user_defined_discount_competes_with_built_ins() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(1, 10)); // 150
        calculator.add_discount(CouponDiscount {
            isbn: isbn(ISBN_B),
            cents: 300,
        });

        let with_b = cart(&[(ISBN_A, 1), (ISBN_B, 1)]);
        assert_eq!(calculator.total_cents(&with_b, &catalog()), Ok(1200));

        // Without B the coupon does not apply, so the bulk discount wins.
        let without_b = cart(&[(ISBN_A, 1)]);
        assert_eq!(calculator.total_cents(&without_b, &catalog()), Ok(900));
    }

    #[test]
    fn discount_larger_than_subtotal_gives_zero() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(CouponDiscount {
            isbn: isbn(ISBN_B),
            cents: 10_000,
        });
        let cart = cart(&[(ISBN_B, 1)]);
        assert_eq!(calculator.total_cents(&cart, &catalog()), Ok(0));
    }

    #[test]
    fn subtotal_errors_are_propagated() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(1, 10));
        let missing = isbn("9790000000001");
        let cart = cart(&[(ISBN_A, 1), ("9790000000001", 1)]);
        assert_eq!(
            calculator.total_cents(&cart, &catalog()),
            Err(SubtotalError::UnknownIsbn(missing))
        );
    }

    #[test]
    fn calculator_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<PriceCalculator>();
    }
}
