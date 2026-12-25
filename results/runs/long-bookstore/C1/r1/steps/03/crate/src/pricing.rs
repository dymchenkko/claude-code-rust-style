//! Computing a cart's total after discounts.

use std::fmt;

use crate::cart::{Cart, SubtotalError};
use crate::catalog::Catalog;
use crate::discount::Discount;

/// Prices carts, applying the best of a set of discounts.
///
/// Discounts do not stack: [`PriceCalculator::total_cents`] subtracts only
/// the single largest one.
///
/// # Examples
///
/// ```
/// use bookshop::{BulkDiscount, Cart, Catalog, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "A. Writer", 1000)?;
///
/// let mut cart = Cart::new();
/// cart.add(isbn, 3)?;
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(BulkDiscount::new(3, 10));
/// assert_eq!(calculator.total_cents(&cart, &catalog)?, 2700);
/// # Ok::<(), Box<dyn std::error::Error>>(())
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

    /// Adds a discount that [`PriceCalculator::total_cents`] will consider.
    ///
    /// Accepts any [`Discount`], built-in or user-defined, including an
    /// already boxed `Box<dyn Discount>`.
    pub fn add_discount(&mut self, discount: impl Discount + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// Returns the cart's subtotal minus the largest discount that applies.
    ///
    /// Each discount's amount is capped at the subtotal, so the total is
    /// never negative. With no discounts, this equals
    /// [`Cart::subtotal_cents`].
    ///
    /// # Errors
    ///
    /// Returns the [`SubtotalError`] from [`Cart::subtotal_cents`] if the
    /// subtotal cannot be computed. Discounts are not consulted in that case.
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        let best_discount = self
            .discounts
            .iter()
            .map(|discount| discount.amount_cents(cart, catalog))
            .max()
            .unwrap_or(0)
            .min(subtotal);
        Ok(subtotal - best_discount)
    }
}

impl fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Discounts are not required to implement `Debug`.
        f.debug_struct("PriceCalculator")
            .field("discount_count", &self.discounts.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discount::{AuthorDiscount, BulkDiscount};
    use crate::isbn::Isbn;

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9781566199094";
    const ISBN_C: &str = "9780000000040";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    /// ISBN_A (1000) and ISBN_B (2000) are by "A. Writer"; ISBN_C (500) is by
    /// "B. Writer".
    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "One", "A. Writer", 1000).unwrap();
        catalog.add(isbn(ISBN_B), "Two", "A. Writer", 2000).unwrap();
        catalog
            .add(isbn(ISBN_C), "Three", "B. Writer", 500)
            .unwrap();
        catalog
    }

    fn cart(lines: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in lines {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    /// A discount that always takes off a fixed amount.
    struct Fixed(u64);

    impl Discount for Fixed {
        fn amount_cents(&self, _cart: &Cart, _catalog: &Catalog) -> u64 {
            self.0
        }
    }

    #[test]
    fn no_discounts_gives_subtotal() {
        let calculator = PriceCalculator::new();
        let cart = cart(&[(ISBN_A, 2), (ISBN_C, 1)]);
        assert_eq!(calculator.total_cents(&cart, &catalog()), Ok(2500));
    }

    #[test]
    fn empty_cart_totals_zero() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(Fixed(100));
        assert_eq!(calculator.total_cents(&Cart::new(), &catalog()), Ok(0));
    }

    #[test]
    fn applies_single_discount() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(AuthorDiscount::new("B. Writer", 20));
        let cart = cart(&[(ISBN_A, 1), (ISBN_C, 2)]);
        // Subtotal 2000; 20% off 1000 of B. Writer books = 200.
        assert_eq!(calculator.total_cents(&cart, &catalog()), Ok(1800));
    }

    #[test]
    fn applies_only_largest_discount() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(AuthorDiscount::new("A. Writer", 10)); // 300
        calculator.add_discount(BulkDiscount::new(3, 15)); // 525
        calculator.add_discount(AuthorDiscount::new("B. Writer", 50)); // 250
        let cart = cart(&[(ISBN_A, 1), (ISBN_B, 1), (ISBN_C, 1)]);
        assert_eq!(calculator.total_cents(&cart, &catalog()), Ok(3500 - 525));
    }

    #[test]
    fn largest_discount_wins_regardless_of_order() {
        let cart = cart(&[(ISBN_A, 1), (ISBN_B, 1), (ISBN_C, 1)]);
        let mut first = PriceCalculator::new();
        first.add_discount(Fixed(100));
        first.add_discount(Fixed(400));
        let mut second = PriceCalculator::new();
        second.add_discount(Fixed(400));
        second.add_discount(Fixed(100));
        assert_eq!(first.total_cents(&cart, &catalog()), Ok(3100));
        assert_eq!(second.total_cents(&cart, &catalog()), Ok(3100));
    }

    #[test]
    fn inapplicable_discounts_leave_subtotal() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(10, 50));
        calculator.add_discount(AuthorDiscount::new("Nobody", 50));
        let cart = cart(&[(ISBN_A, 1)]);
        assert_eq!(calculator.total_cents(&cart, &catalog()), Ok(1000));
    }

    #[test]
    fn discount_is_capped_at_subtotal() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(Fixed(u64::MAX));
        let cart = cart(&[(ISBN_A, 1)]);
        assert_eq!(calculator.total_cents(&cart, &catalog()), Ok(0));
    }

    #[test]
    fn accepts_boxed_discount() {
        let mut calculator = PriceCalculator::new();
        let boxed: Box<dyn Discount> = Box::new(Fixed(250));
        calculator.add_discount(boxed);
        let cart = cart(&[(ISBN_A, 1)]);
        assert_eq!(calculator.total_cents(&cart, &catalog()), Ok(750));
    }

    #[test]
    fn propagates_subtotal_error_without_consulting_discounts() {
        struct Panics;
        impl Discount for Panics {
            fn amount_cents(&self, _cart: &Cart, _catalog: &Catalog) -> u64 {
                panic!("discount should not be consulted");
            }
        }

        let mut calculator = PriceCalculator::new();
        calculator.add_discount(Panics);
        let cart = cart(&[(ISBN_A, 1)]);
        assert_eq!(
            calculator.total_cents(&cart, &Catalog::new()),
            Err(SubtotalError::UnknownIsbn(isbn(ISBN_A)))
        );
    }

    #[test]
    fn calculator_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<PriceCalculator>();
    }

    #[test]
    fn debug_shows_discount_count() {
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(Fixed(1));
        assert_eq!(
            format!("{calculator:?}"),
            "PriceCalculator { discount_count: 1 }"
        );
    }
}
