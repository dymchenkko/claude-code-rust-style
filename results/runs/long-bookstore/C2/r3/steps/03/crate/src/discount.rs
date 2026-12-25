//! Discounts and the [`Discount`] extension point.

use std::backtrace::Backtrace;
use std::fmt;

use crate::{Cart, Catalog, SubtotalError};

/// A rule that takes some amount off a cart's price.
///
/// Implement this trait to define your own kinds of discount, then register
/// them with [`PriceCalculator::add_discount`](crate::PriceCalculator::add_discount).
///
/// A discount receives a [`PricingContext`], which gives it the cart, the
/// catalog and the cart's already-computed subtotal. Every ISBN in the cart is
/// guaranteed to be in the catalog.
///
/// Discounts must be [`Send`] and [`Sync`] so that a
/// [`PriceCalculator`](crate::PriceCalculator) can be shared across threads.
///
/// # Examples
///
/// A discount that takes a flat amount off any non-empty cart:
///
/// ```
/// use bookshop::{Cart, Catalog, Discount, Isbn, PriceCalculator, PricingContext};
///
/// struct FlatDiscount(u64);
///
/// impl Discount for FlatDiscount {
///     fn discount_cents(&self, context: &PricingContext<'_>) -> u64 {
///         if context.cart().is_empty() { 0 } else { self.0 }
///     }
/// }
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "Ada", 2_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 1)?;
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(FlatDiscount(500));
/// assert_eq!(calculator.total_cents(&cart, &catalog)?, 1_500);
/// # Ok(())
/// # }
/// ```
pub trait Discount: Send + Sync {
    /// Returns how many cents this discount takes off the cart, or 0 if it
    /// does not apply.
    ///
    /// Returning more than [`PricingContext::subtotal_cents`] is allowed; the
    /// calculator never takes off more than the subtotal.
    fn discount_cents(&self, context: &PricingContext<'_>) -> u64;
}

/// What a [`Discount`] can see when deciding how much to take off.
///
/// A `PricingContext` can only be created for a cart whose subtotal can be
/// computed, so discounts can rely on every ISBN in [`cart`](Self::cart) being
/// in [`catalog`](Self::catalog).
#[derive(Debug, Clone, Copy)]
pub struct PricingContext<'a> {
    cart: &'a Cart,
    catalog: &'a Catalog,
    subtotal_cents: u64,
}

impl<'a> PricingContext<'a> {
    /// Creates a context for pricing `cart` against `catalog`.
    ///
    /// This is mainly useful for testing your own [`Discount`]s.
    ///
    /// # Errors
    ///
    /// Returns the [`SubtotalError`] from [`Cart::subtotal_cents`] if the
    /// subtotal cannot be computed.
    pub fn new(cart: &'a Cart, catalog: &'a Catalog) -> Result<Self, SubtotalError> {
        let subtotal_cents = cart.subtotal_cents(catalog)?;
        Ok(Self {
            cart,
            catalog,
            subtotal_cents,
        })
    }

    /// Returns the cart being priced.
    #[must_use]
    pub fn cart(&self) -> &'a Cart {
        self.cart
    }

    /// Returns the catalog the cart is priced against.
    #[must_use]
    pub fn catalog(&self) -> &'a Catalog {
        self.catalog
    }

    /// Returns the cart's subtotal before any discount, in cents.
    #[must_use]
    pub fn subtotal_cents(&self) -> u64 {
        self.subtotal_cents
    }
}

/// Returns `percent`% of `amount`, rounded down. `percent` must be at most 100.
fn percent_of(amount: u64, percent: u8) -> u64 {
    let result = u128::from(amount) * u128::from(percent) / 100;
    // Cannot fail: with percent <= 100 the result is at most `amount`.
    u64::try_from(result).unwrap_or(amount)
}

/// Checks that `percent` is a valid percentage.
fn check_percent(percent: u8) -> Result<u8, InvalidPercentError> {
    if percent <= 100 {
        Ok(percent)
    } else {
        Err(InvalidPercentError::new(percent))
    }
}

/// Takes a percentage off every copy of every book by one author.
///
/// The discount on each copy is rounded down to a whole cent, so a 10%
/// discount on a 1,999-cent book takes 199 cents off each copy.
///
/// The author must match [`Book::author`](crate::Book::author) exactly
/// (case-sensitive).
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, Cart, Catalog, Discount, Isbn, PricingContext};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "Ada", 1_999)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 2)?;
///
/// let discount = AuthorDiscount::new("Ada", 10)?;
/// let context = PricingContext::new(&cart, &catalog)?;
/// assert_eq!(discount.discount_cents(&context), 2 * 199);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// Creates a discount of `percent`% on every copy by `author`.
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

    /// Returns the author whose books are discounted.
    #[must_use]
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Returns the percentage taken off each copy.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for AuthorDiscount {
    fn discount_cents(&self, context: &PricingContext<'_>) -> u64 {
        context
            .cart()
            .lines()
            .filter_map(|line| {
                let book = context.catalog().get(line.isbn())?;
                (book.author() == self.author).then(|| {
                    percent_of(book.price_cents(), self.percent)
                        .saturating_mul(u64::from(line.quantity()))
                })
            })
            .fold(0, u64::saturating_add)
    }
}

/// Takes a percentage off the whole subtotal when the cart holds at least a
/// minimum number of copies.
///
/// The discount is rounded down to a whole cent.
///
/// # Examples
///
/// ```
/// use bookshop::{BulkDiscount, Cart, Catalog, Discount, Isbn, PricingContext};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "Ada", 1_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 5)?;
///
/// let discount = BulkDiscount::new(5, 15)?;
/// let context = PricingContext::new(&cart, &catalog)?;
/// assert_eq!(discount.discount_cents(&context), 750);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Creates a discount of `percent`% off the subtotal for carts holding at
    /// least `min_items` copies in total.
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

    /// Returns the minimum number of copies needed for the discount to apply.
    #[must_use]
    pub fn min_items(&self) -> u32 {
        self.min_items
    }

    /// Returns the percentage taken off the subtotal.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for BulkDiscount {
    fn discount_cents(&self, context: &PricingContext<'_>) -> u64 {
        if context.cart().item_count() >= self.min_items {
            percent_of(context.subtotal_cents(), self.percent)
        } else {
            0
        }
    }
}

/// The error returned when a discount percentage is greater than 100.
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
    pub fn percent(&self) -> u8 {
        self.percent
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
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
    const C: &str = "9781861972712";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Signals", "Ada", 1_999).unwrap();
        catalog.add(isbn(B), "Systems", "Grace", 2_500).unwrap();
        catalog.add(isbn(C), "Structures", "Ada", 5).unwrap();
        catalog
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in items {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    fn apply(discount: &impl Discount, cart: &Cart, catalog: &Catalog) -> u64 {
        discount.discount_cents(&PricingContext::new(cart, catalog).unwrap())
    }

    #[test]
    fn percent_of_rounds_down() {
        assert_eq!(percent_of(1_999, 10), 199);
        assert_eq!(percent_of(5, 10), 0);
        assert_eq!(percent_of(100, 33), 33);
        assert_eq!(percent_of(0, 50), 0);
        assert_eq!(percent_of(u64::MAX, 100), u64::MAX);
        assert_eq!(percent_of(u64::MAX, 50), u64::MAX / 2);
    }

    #[test]
    fn percent_over_100_is_rejected() {
        let err = AuthorDiscount::new("Ada", 101).unwrap_err();
        assert_eq!(err.percent(), 101);
        assert!(err.to_string().contains("101"), "{err}");
        assert_eq!(BulkDiscount::new(1, 255).unwrap_err().percent(), 255);
        assert!(AuthorDiscount::new("Ada", 100).is_ok());
        assert!(BulkDiscount::new(1, 0).is_ok());
    }

    #[test]
    fn context_exposes_cart_catalog_and_subtotal() {
        let catalog = catalog();
        let cart = cart(&[(A, 1), (B, 2)]);
        let context = PricingContext::new(&cart, &catalog).unwrap();
        assert_eq!(context.subtotal_cents(), 1_999 + 5_000);
        assert_eq!(context.cart().item_count(), 3);
        assert!(context.catalog().contains(&isbn(B)));
    }

    #[test]
    fn context_rejects_cart_with_unknown_isbn() {
        let cart = cart(&[(A, 1)]);
        let err = PricingContext::new(&cart, &Catalog::new()).unwrap_err();
        assert_eq!(err.missing_isbns(), [isbn(A)]);
    }

    #[test]
    fn author_discount_applies_per_copy_to_matching_books_only() {
        let catalog = catalog();
        let discount = AuthorDiscount::new("Ada", 10).unwrap();
        // A: 199 off each of 3 copies; B is by Grace; C: 10% of 5 rounds to 0.
        let cart = cart(&[(A, 3), (B, 2), (C, 4)]);
        assert_eq!(apply(&discount, &cart, &catalog), 3 * 199);
    }

    #[test]
    fn author_discount_rounds_each_copy_down() {
        let catalog = catalog();
        let discount = AuthorDiscount::new("Ada", 10).unwrap();
        // 10 copies of a 5-cent book: each copy's 0.5-cent discount rounds to 0.
        assert_eq!(apply(&discount, &cart(&[(C, 10)]), &catalog), 0);
    }

    #[test]
    fn author_discount_without_matching_books_is_zero() {
        let catalog = catalog();
        let cart = cart(&[(B, 2)]);
        assert_eq!(
            apply(&AuthorDiscount::new("Ada", 50).unwrap(), &cart, &catalog),
            0
        );
        // Matching is case-sensitive and exact.
        assert_eq!(
            apply(&AuthorDiscount::new("grace", 50).unwrap(), &cart, &catalog),
            0
        );
        assert_eq!(
            apply(
                &AuthorDiscount::new("Ada", 50).unwrap(),
                &Cart::new(),
                &catalog
            ),
            0
        );
    }

    #[test]
    fn author_discount_of_100_percent_is_full_price() {
        let catalog = catalog();
        let cart = cart(&[(A, 2), (B, 1)]);
        assert_eq!(
            apply(&AuthorDiscount::new("Grace", 100).unwrap(), &cart, &catalog),
            2_500
        );
    }

    #[test]
    fn bulk_discount_applies_at_threshold() {
        let catalog = catalog();
        let discount = BulkDiscount::new(3, 10).unwrap();

        let below = cart(&[(A, 1), (B, 1)]);
        assert_eq!(apply(&discount, &below, &catalog), 0);

        let at = cart(&[(A, 1), (B, 2)]);
        // 10% of 6_999, rounded down.
        assert_eq!(apply(&discount, &at, &catalog), 699);

        let above = cart(&[(A, 5)]);
        // 10% of 9_995, rounded down.
        assert_eq!(apply(&discount, &above, &catalog), 999);
    }

    #[test]
    fn bulk_discount_with_zero_minimum_always_applies() {
        let catalog = catalog();
        let discount = BulkDiscount::new(0, 50).unwrap();
        assert_eq!(apply(&discount, &Cart::new(), &catalog), 0);
        assert_eq!(apply(&discount, &cart(&[(B, 1)]), &catalog), 1_250);
    }

    #[test]
    fn discounts_handle_extreme_prices() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Pricey", "Ada", u64::MAX).unwrap();
        let cart = cart(&[(A, 1)]);
        assert_eq!(
            apply(&AuthorDiscount::new("Ada", 100).unwrap(), &cart, &catalog),
            u64::MAX
        );
        assert_eq!(
            apply(&BulkDiscount::new(1, 100).unwrap(), &cart, &catalog),
            u64::MAX
        );
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_traits<T: Send + Sync>() {}
        assert_traits::<AuthorDiscount>();
        assert_traits::<BulkDiscount>();
        assert_traits::<PricingContext<'_>>();
        assert_traits::<InvalidPercentError>();
    }
}
